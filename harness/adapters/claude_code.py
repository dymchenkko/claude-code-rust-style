"""Claude Code adapter.

Every run gets its own HOME and CLAUDE_CONFIG_DIR, so nothing from the machine's own Claude
Code setup (user CLAUDE.md, plugins, skills, memory, settings, MCP servers) leaks in, and
nothing carries over between runs. Auth is a subscription token only
(CLAUDE_CODE_OAUTH_TOKEN or .secrets/claude-token); paid API keys are refused.
"""
import json
import os
import shutil
import subprocess
import tempfile
import time
import uuid
from pathlib import Path

from common import ROOT, plugin_dir

NAME = "claude-code"
TOKEN_FILE = ROOT / ".secrets" / "claude-token"


def auth_env():
    """Subscription login token only. A paid API key is refused on purpose: this project must
    never create per-token charges (owner's decision, 2026-11-27)."""
    if os.environ.get("ANTHROPIC_API_KEY"):
        raise SystemExit("ANTHROPIC_API_KEY is set. This project runs only on a subscription "
                         "token, never a paid API key. Unset it and use .secrets/claude-token.")
    tok = os.environ.get("CLAUDE_CODE_OAUTH_TOKEN", "")
    if not tok and TOKEN_FILE.is_file():
        tok = TOKEN_FILE.read_text().strip()
    if not tok.startswith("sk-ant-oat"):
        raise SystemExit(
            "No subscription token. Run `claude setup-token` in a terminal and save the "
            f"sk-ant-oat... token to {TOKEN_FILE}. Paid API keys (sk-ant-api...) are refused.")
    return {"CLAUDE_CODE_OAUTH_TOKEN": tok}


def version():
    out = subprocess.run(["claude", "--version"], capture_output=True, text=True).stdout
    return out.strip()


def prepare(workspace, cond):
    """Apply the agent-specific parts of a condition to a fresh workspace."""
    if cf := cond.get("context_file"):
        shutil.copy(ROOT / cf["path"], Path(workspace) / "CLAUDE.md")


def isolated_env(home, config):
    """A minimal environment: fresh HOME and Claude config, the machine's Rust toolchain."""
    real_home = Path.home()
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(home),
        "USER": os.environ.get("USER", "bench"),
        "LANG": "en_US.UTF-8",
        "TERM": "dumb",
        "TMPDIR": os.environ.get("TMPDIR", "/tmp"),
        "CLAUDE_CONFIG_DIR": str(config),
        "DISABLE_AUTOUPDATER": "1",
        # Toolchain stays the machine's; only Claude's config is isolated.
        "CARGO_HOME": os.environ.get("CARGO_HOME", str(real_home / ".cargo")),
        "RUSTUP_HOME": os.environ.get("RUSTUP_HOME", str(real_home / ".rustup")),
    }
    env.update(auth_env())
    return env


def usage_from_transcript(path):
    """Latest subscription usage windows reported in a stream-json transcript:
    {"five_hour": (utilization 0..1, resets_at epoch), "seven_day": (...)}; {} if none."""
    windows = {}
    for line in Path(path).read_text(errors="replace").splitlines():
        if '"rate_limit_event"' not in line:
            continue
        try:
            info = json.loads(line).get("rate_limit_info") or {}
        except json.JSONDecodeError:
            continue
        for name, w in (info.get("unifiedWindows") or {}).items():
            if isinstance(w, dict) and w.get("utilization") is not None:
                windows[name] = (float(w["utilization"]), w.get("resetsAt"))
    return windows


def probe_usage():
    """Ask the subscription for its current usage with a one-word Haiku request (tiny usage)."""
    with tempfile.TemporaryDirectory(prefix="rsa-probe-") as tmp:
        tmp = Path(tmp)
        (tmp / "home").mkdir()
        (tmp / "config").mkdir()
        out = tmp / "probe.jsonl"
        with open(out, "w") as f:
            subprocess.run(["claude", "-p", "Reply with just: ok", "--model", "claude-haiku-5-5",
                            "--output-format", "stream-json", "--verbose", "--tools", "",
                            "--no-session-persistence"], cwd=tmp, stdout=f, stderr=subprocess.DEVNULL,
                           stdin=subprocess.DEVNULL, env=isolated_env(tmp / "home", tmp / "config"),
                           timeout=180)
        return usage_from_transcript(out)


class Session:
    def __init__(self, run_sandbox, workspace, cond, model, effort=None, budget_usd=None,
                 timeout_s=2400):
        self.workspace = Path(workspace)
        self.home = Path(run_sandbox) / "home"
        self.config = Path(run_sandbox) / "claude-config"
        self.home.mkdir(parents=True, exist_ok=True)
        self.config.mkdir(parents=True, exist_ok=True)
        self.cond = cond
        self.model = model
        self.effort = effort
        self.budget_usd = budget_usd
        self.timeout_s = timeout_s
        self.session_id = str(uuid.uuid4())
        self.steps_done = 0

    def _env(self):
        return isolated_env(self.home, self.config)

    def run_step(self, prompt, transcript_path):
        cmd = [
            "claude", "-p", prompt,
            "--output-format", "stream-json", "--verbose",
            "--model", self.model,
            "--permission-mode", "bypassPermissions",
        ]
        cmd += ["--session-id", self.session_id] if self.steps_done == 0 else ["--resume", self.session_id]
        if self.effort:
            cmd += ["--effort", self.effort]
        if self.budget_usd:
            cmd += ["--max-budget-usd", str(self.budget_usd)]
        if self.cond.get("plugin"):
            cmd += ["--plugin-dir", str(plugin_dir(self.cond))]

        t0 = time.time()
        timed_out = False
        with open(transcript_path, "w") as out, open(str(transcript_path) + ".stderr", "w") as err:
            try:
                code = subprocess.run(cmd, cwd=self.workspace, env=self._env(), stdout=out,
                                      stderr=err, stdin=subprocess.DEVNULL,
                                      timeout=self.timeout_s).returncode
            except subprocess.TimeoutExpired:
                code, timed_out = None, True
        wall = time.time() - t0
        self.steps_done += 1

        init, result, tool_uses = None, None, {}
        for line in Path(transcript_path).read_text().splitlines():
            try:
                msg = json.loads(line)
            except json.JSONDecodeError:
                continue
            if msg.get("type") == "system" and msg.get("subtype") == "init" and init is None:
                init = msg
            elif msg.get("type") == "result":
                result = msg
            elif msg.get("type") == "assistant":
                for block in msg.get("message", {}).get("content", []):
                    if block.get("type") == "tool_use":
                        tool_uses[block["name"]] = tool_uses.get(block["name"], 0) + 1
        return {
            "exit_code": code,
            "timed_out": timed_out,
            "wall_s": round(wall, 1),
            "init": summarize_init(init),
            "tool_uses": tool_uses,
            "result": {k: result.get(k) for k in (
                "subtype", "is_error", "num_turns", "duration_ms", "duration_api_ms",
                "total_cost_usd", "usage", "modelUsage", "terminal_reason", "session_id",
                "permission_denials", "api_error_status")} | {
                "result_text": str(result.get("result") or "")[:500]} if result else None,
        }


def summarize_init(init):
    """What the session started with: used to verify each condition's isolation."""
    if not init:
        return None
    keep = ("claude_code_version", "model", "cwd", "permissionMode", "tools", "mcp_servers",
            "plugins", "skills", "slash_commands", "agents", "memory_paths", "output_style")
    return {k: init.get(k) for k in keep if k in init}
