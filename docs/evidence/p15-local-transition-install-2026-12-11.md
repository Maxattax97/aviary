# Local data transition, startup and installed skill, 2026-12-11

On Linux 7.3.4 x86_64 with Python 3.14.8, SQLite CLI and loopback access,
built an isolated archive of `fd56fd1f1b1386d842a3ec812b42ba7416708ced`
using `CCACHE_DISABLE=1 cargo build --locked --offline`. These procedures
passed in temporary directories with isolated per-user data and state paths:

- `python3 tests/data_transition.py`: documented SQLite backup preserves
  source and records, refuses an existing destination, retains an offline WAL,
  and leaves a failed backup and source intact for inspection.
- `python3 tests/data_transition_live_upgrade.py`: the documented backup is
  opened and upgraded by a real service; original IDs and every field supplied
  in the legacy decision and notice payloads are retrieved afterward. The
  source remains unchanged. The updated test had Git blob ID
  `ca7f12ff5d7ce04c025c37326d475549a20e0178`.
- `python3 tests/auto_startup.py`: concurrent automatic startup and reuse,
  common state across two working directories under the same isolated XDG
  paths, service persistence and restart, and explicit endpoint conflicts.
  A rerun against the same candidate with `tests/auto_startup.py` blob
  `dce48bf836f9c784ca45361abe6b0fad756e8511` also checked identical database
  and log paths from both directories, and used Linux procfs to verify the
  managed service's stderr points to that log before and after restart.
- `python3 tests/startup_smoke.py`: a service with an explicit relative
  database in a fresh directory survives terminal closure and recovers request
  and reply state.
- `python3 tests/skill_smoke.py`: a copied installed CLI provides its bundled
  skill and executes the documented examples against a matching local service.

The transition fixture contains two representative legacy records, not every
possible historical schema or application dataset. Local process restart is
not an OS-crash test; the isolated listener is not the normal default port.
These checks do not establish other supported platforms, representative operator
acceptance or remote operation. P-15.1 and P-15.2 remain OPEN pending full
criterion and prerequisite audit and applicable broader acceptance.
