# `maintenance` Crate Contract

"Pause and flush": for as long as a backup is made, nothing changes the files it copies. Every process that
writes them asks here first.

## Inputs
- The state folder, shared by every process that writes (`PEESO_MAINTENANCE`), and best outside of what is backed up.
- For `flush`: how long the pause may last, and the files and folders to bring to disk.

## Outputs
- `writing()`: leave to write, held until it is dropped, or the error `Paused`.
- `append(…)`: one line at the end of a log. While paused it is held in the state folder and added later.
- `hold(…)` and `apply_held(…)`: the same for what is no plain line, put in its place by the caller.
- `flush`: waits for running writes, starts the pause, syncs the files, gives the pause's id.
- `resume`: ends the pause. An error when it was over before, or is not the one asked for.
- `tick()`: notes a pause that ran out. `end_early(…)`: for what must be deleted at once.
- `<state folder>/log`: time (UTC), what happened, the pause's id. Never what anyone wrote.

## Rules
- The pause is a file with an end time. Every writer compares the clock, so it ends by itself after a crash or a
  restart too, with nobody there to end it. A clock set back to before its start ends it as well.
- A leave inside another one of the same thread is part of it. New writers can't keep `flush` waiting.
- A writer holds a shared lock on `lock`, `flush` and `resume` an exclusive one. So no write is under way when a
  pause starts, and none began before `resume` says that the copy is good.
- Without a state folder, or while `lock` was never made, nothing is paused and nothing is written there.
- What is held is readable by the owner of the process only, and deleted once it is in its place.

## Forbidden Operations
- Saying that a pause held when it didn't; dropping a held line, unless the folder it belongs in is gone;
  network access.
