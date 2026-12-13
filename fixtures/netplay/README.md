`seated.wire` contains one pinned Java Forge lobby update. A local host assigned slot 1 to an empty-deck fixture player. Run `bash tools/reference.sh --client-interop` to check the fixture and the Rust client against the Java protocol.

`resume.wire` contains a `setGameView` call with the view of an empty match and the sequence number `-1`, matching the Java server's fallback full-state push during reconnect. The interoperability check verifies the recording with Java before starting the loopback server.

The `objects` directory holds streams written by the pinned Java `CObjectOutputStream` for the deserialization tests. The fixtures cover a map with a nested list, a harmless file value inside a map, a no-op proxy and a chain of nested lists. Run `bash tools/reference.sh --object-interop --capture` to regenerate the four streams.

The `forwarder` directory holds one trace per original `GameEventForwarderTest` scenario. The capture runs the upstream assertions with a fixed seed and records event classes, card zone changes, explicit flushes and the emitted batches. Each emitted batch records the input event positions and a checksum of the card zones visible at that boundary. Run `bash tools/reference.sh --forwarder-interop` to compare a fresh capture with these fixtures, or pass `--capture` as a second argument to refresh them.
