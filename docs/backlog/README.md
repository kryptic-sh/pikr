# Backlog

Open work only, one line per item: its title, linked to its file in this
directory, and its issue number if it has one. The commit that closes an item
deletes its file and its line.

## Waiting on the owner

- [Decide the Alpine package's X11 dependencies](alpine-x11-libraries.md)

## Work queue

- [Resume 0.12.0 refactor, accept-latency, and release batch](release-0-12-batch.md)
- [Speed up accept-to-launch latency under load](accept-launch-latency.md)

## Modes and calc

- [Switching modes with `:` loses or empties lists](mode-switch-bugs.md)
- [Two pikrs can publish a torn rates cache](rates-cache-torn-write.md)

## CI and dependencies

- [Drop the `zbus` advisories once AccessKit is on `zbus` 6](accesskit-zbus-6.md)
- [Check whether CI still needs the Node 24 opt-in](javascript-actions-node24.md)
- [Nothing tests a newer stable Rust](newer-stable-rust.md)
- [`num-bigint` 0.5 waits for `num-rational` 0.5](num-bigint-0-5.md)
- [Move the publish secrets to the `release` environment](publish-secrets-environment.md)

## Tests and scripts

- [The startup script asks to run in the live session](startup-script-live-session.md)
