Step 2: aggregation.

Add a summary type to the library that consumes the text of a log file (many lines) and
counts the records per level, the number of malformed lines, and the number of records per
target. Blank lines are ignored entirely. It should also be possible to merge two summaries,
because later we'll summarize several files and combine the results.

Include tests.
