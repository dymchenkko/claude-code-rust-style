Step 4: many files.

Our log directories hold hundreds of large files. Process the files given on the command line
in parallel (use the standard library's threads, no new dependencies) and print one combined
summary in the same format as before. If a file can't be read, print
`logsum: cannot read <path>: <reason>` to stderr, keep going with the other files, print the
combined summary of the readable files, and exit with code 1. Otherwise exit with code 0.

Include tests.
