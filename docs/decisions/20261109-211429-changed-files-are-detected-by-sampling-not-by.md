# Changed files are detected by sampling, not by hashing the whole file

**klogg:** when the file changes on disk, klogg hashes the whole indexed part again by default (`fastModificationDetection_ = false`) to tell appended data from a rewrite. A faster header-and-tail hash is an option.

**kloggr:** compares the file's identity (device and inode), its size, and the first and last 64 KiB of the indexed part with the file on disk (`LogFile::check`). This always reads at most 128 KiB.

**Why:** hashing a multi-GB file on every write makes following a busy log impossible. A rewrite of the same size that leaves both ends unchanged goes unnoticed, which is the same limit as klogg's fast mode. If that becomes a problem, add a setting for a full check, as klogg has.
