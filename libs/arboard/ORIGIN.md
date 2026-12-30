Starts from: rustdesk-org/arboard commit c7d5781f563176df9efd8df6287e823fb1b9bed5, the revision pinned by the released RustDesk source.

The Windows reader adds an opt-in strict read for a named clipboard format. It preserves the ordinary reader's behavior and prevents forwarding clipboard content when the RustDesk owner marker is present but cannot be read. The original MIT and Apache-2.0 licenses are included with the source.
