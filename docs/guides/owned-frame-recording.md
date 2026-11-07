# Record an owned native surface

The owned UI evaluator can keep consecutive native render readbacks for video
review without capturing the desktop or spending its eight inline-image slots.
Use the existing immutable artifact, output claim, fixture, and cleanup lifecycle
described in the README's owned native workflow.

After mounting a fixture, `OwnedEvaluationClient.recordFrame(target)` returns an
atomic frame, state, elements, layout, and a `recording` receipt. The PNG remains
under that process's private session directory. The relative filename is fixed
by the evaluator: `recorded-frames/frame-0001.png`, then the next sequence number.
The caller cannot choose a destination in the protocol.

```ts
const frame = await client.recordFrame(target);
const receipt = frame.recording!;
// Read join(client.driver.sessionDir, receipt.file), verify its byte length
// and SHA-256 against the receipt, then copy it into the claimed evidence folder.
// Preserve the frame identity and capture timestamps beside the PNG.
```

Each runtime may record at most 512 PNGs and 128 MiB in total. Existing frame,
request, lifetime, image-size, ownership, and exact-target limits still apply.
Inline image responses remain limited to eight. The client rejects substituted
paths, sequence numbers, sizes, hashes, cumulative byte counts, and limits.
`captureFrame` accepts `recordImage: true` only with `includeImage: false`.
The catalog advertises the version and limits in `recordedFrames`.

Schedule recording around identity-bound interactions. A background readback
must not land between observing a painted control and dispatching its click.
Keep the original stale-target checks; do not retry against a changed intent
merely to obtain a film. Log capture timestamps so recorder gaps can be
distinguished from app behavior.

These are native GPUI readbacks from an owned hidden window. They do not prove
WindowServer composition, native glass, physical input, audio, or external
effects. Label real-time sampling and any repeated encoding frames. Never
present a sequence of archival screenshots as continuous motion.

Copy verified recordings before closing and removing the exact owned session
directory, retain the managed cleanup receipt, and keep recordings private
unless the user authorized publication.

Validation:

```sh
bun test ./scripts/devtools/owned-evaluation.test.ts
./scripts/agentic/agent-cargo.sh test --lib recording_refuses_frame_and_byte_exhaustion
```
