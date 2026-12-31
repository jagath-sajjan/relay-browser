# Progress

## 2026 12 30

Cloned the empty remote on main. Reviewed the Blood site visually. The host is macOS 27.0.1 on Apple Silicon with Rust 1.100.1. No source, license or history was present.

Stage 0. A throwaway Tao and Wry probe in target/probe passed on macOS. It required independent shell and page messages, a reported 390 × 844 content area at 50% scale, a DOM click, an observed HTTP 503, rejection of a cross origin read, and working history navigation. A timeout or missing check failed the run. Preparing a disposable Debian guest for the second engine check.

Checked WebKitGTK 4.1 APIs and WebView2 distribution and security defaults. The equivalent Windows probe linked for x86_64 using LLVM MinGW. A first Debian guest had an ext4 checksum failure. Reprovisioned with a fresh image and explicit disk synchronization. Loopback URL tests pass. Selected Tao and Wry based on the macOS probe, available GTK integration and Windows build. Runtime verification for other systems is tracked separately.

Stage 0 checks passed on Debian 13 ARM64 with WebKitGTK 2.54.5 in Xvfb. Enabling the sandbox after creating a view failed. The revised probe created a private WebContext, enabled the sandbox first and verified the related view used that exact context. Both contexts and all six checks passed. Cached virtual disk access resolved guest corruption. The macOS browser shell opens and has been visually inspected.

Stage 1. Exercised address input, link activation, browser history, reload, command filtering and resize through macOS accessibility and keyboard events. Inspected both native windows. Linux checks use Xvfb and Openbox. Installed a missing CJK system font only inside the test guest.

Stage 2. WebKit truncated fractional layout sizes. AppKit now scales a parent view and GTK uses a zoom interval that accounts for truncation. Ten measured custom and preset sizes matched on macOS, including 390 × 844. On Debian the page matched 390 × 844, 391 × 845 and 1440 × 900. The UI displays measured size and flags mismatches.

## 2026 12 31

Stage 3. The native app recorded Express, Calculate shipping and the real HTTP 503 at 390 × 844 on macOS and Debian. Checked the link to the second click, reload, stopping capture and unsaved session confirmation. Command completion now restores the previous timeline. Portable tests cover privacy, evidence, ordering and limits.

Stage 4. Verified file preview, import without navigation and native export on macOS. The sample in fixtures is a real export. Compared every field to the expected schema, including the absence of test query and fragment values. Checked malformed and unsupported input, limits, engine variants, atomic writes and overwrite protection in Rust tests.

Stage 5. Imported the macOS export in a fresh process. A loopback override from 4174 to 4175, explicit approval and three manual steps reproduced the visible delivery error. Both macOS and Debian measured 390 × 844 and confirmed the matching HTTP 503. Checked pause, resume and rejection of a remote destination. This was one operator using two systems.

An additional 11 step macOS test passed with XHR, a delayed fetch, client routing, a link, Back, Forward and Reload. Verified Web Inspector displayed the DOM. The Linux accessibility test now repeats the entire fixture scenario in Xvfb and passed three consecutive runs, including native export.

Stage 6. Linked release binaries on Apple Silicon and Debian ARM64. Cross compiled a Windows x86_64 GUI executable with LLVM MinGW. Verified the loader against the official SDK. Windows execution and independent developer testing remain outstanding.

Final checks. Tightened object and enum validation and bounded decoding. Creating the page only on first navigation reduced blank window memory in Xvfb from 483876 to 351993 KiB of combined proportional set size. The sample used 526188 KiB. GTK replay now waits for the measured viewport. The extracted Linux archive passed the complete desktop test, including missing target handling. The macOS app passed local signature verification and opened the sample. Both platforms passed Clippy and 24 Rust tests.

On the M1, seven warm launches of the packaged app had a median of 358 ms to first visible window. The host used 0.01 s CPU over 10 idle seconds. OS caches were retained. The final 1024 event benchmark measured 0.605 ms to encode and 0.853 ms to decode including validation. See CONTRIBUTING.md to repeat.
