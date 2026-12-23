### A quoted number is no longer read into a number field

**A setting that wants a number now refuses a quoted one, such as `"7"` (#2474).**
The YAML parser moved to `serde-saphyr` 3.1.0, which reads quoted text as text.
Releases cli/v0.32.0 to cli/v0.34.0 read the quoted number.
Earlier releases refused it, as this one does.

To fix a refused file, remove the quotes. The error names the line and the column.
A property value does not change: a quoted number there was always text.

Both parser versions were compared over 23,653 tracked documents in 23 repositories.
Every document read to the same tree and was written back to the same bytes.
