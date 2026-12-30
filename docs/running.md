# Running it

The dev build, the relaunch after a change, and the clean-up after a release.

```
cargo build -p kotoba-app && scripts/relaunch.sh   # quit the running Kotoba, start the new build as an app
scripts/dev-app.sh                                 # start the build as target/debug/dev.noindex/Kotoba.app
```

On a Mac the build runs as a bundle (`com.pingfanhu.kotoba.dev`), signed with the developer's identity, so the microphone and Accessibility given to it outlive a rebuild. The release (`com.pingfanhu.kotoba`) is a separate entry in Privacy & Security, given on its own.

**One Kotoba at a time.** A Kotoba opened while another runs, the release or the build, asks the other to quit and makes it a few seconds on (`sys::end_other_kotobas`): two would each take dictation's key. A probe copy, with its own `KOTOBA_HOME`, ends none (`docs/probing.md`). After a change to the app, build it and run `scripts/relaunch.sh` as the last command. A change to documents alone needs no relaunch.

A release ends with nothing compiled left: `scripts/release-clean.sh` deletes `target/` and `dist/` and empties the virtual machines (`docs/release.md`, step 8).
