# Share one Mac desktop screenshot

On macOS 14.2 or later, open **Share Desktop Screenshot** from your Applications folder or Spotlight. macOS asks which display to share. Put the relevant window on that display and choose **Share**, or cancel. The helper saves one PNG and quits. It does not operate Finder, control input, record audio/video, or start a background service. Each new image requires another selection in Apple's picker. Other visible windows on the selected display can appear in the image; hide anything private before sharing.

## Agent access

```sh
python3 scripts/devtools/desktop-shot/shot.py request
python3 scripts/devtools/desktop-shot/shot.py status REQUEST_UUID
python3 scripts/devtools/desktop-shot/shot.py list
```

`request` opens the system picker and returns the request ID. `awaiting_selection` means the helper started, not that the user saw the dialog or shared a screen. `launch_requested_unconfirmed` means the launch request succeeded without a helper receipt; check `status` before trying anything else. Manual launches allocate their own IDs; `list` finds them. Only `captured` supplies an image path. To inspect the shared picture, use the agent's file/image reader on that path; doing so shares those pixels with the model processing the conversation. Cancelled, expired, unavailable, and failed requests do not authorize a retry. A picker request expires after five minutes. Screen sharing grants always come from the local user, not an automation click.

Receipts and images are held in private per-request directories under `~/Library/Application Support/Script Kit Desktop Shots/`. Delete a request directory to remove its local image and receipt. Max image dimension: 2048 px. The helper does not upload images or delete prior shots. This operates independently of Script Kit’s hidden-render tests.

## Installation

`bash scripts/devtools/desktop-shot/install.sh` builds and ad-hoc signs a fresh `~/Applications/Share Desktop Screenshot.app`. Requires clang and a macOS 14.2+ SDK; set `CC` and `SDKROOT` if the default Xcode is older. The installer refuses to overwrite an existing bundle. The helper uses `SCContentSharingPicker` and `SCScreenshotManager`, not an unrestricted screen stream or a global Screen Recording grant. Noninteractive/CI requests and an explicit `SCRIPT_KIT_ALLOW_SCREEN_CAPTURE=0` are refused.
