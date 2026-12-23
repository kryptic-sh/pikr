# Two pikrs can publish a torn rates cache

2026-12-23

`write_atomically` in `modes::calc::rates` uses one fixed `.partial` name, so
one process can rename the file while another is still writing it. The reader
then finds no rates and fetches again. Found by reading the code, not
reproduced.
