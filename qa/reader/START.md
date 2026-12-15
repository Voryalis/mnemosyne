# Mnemosyne PR 13 · Attachment and BibTeX preview

This Linux x86_64 test build uses commit cc9340f and the Java backend from v0.1.2. The desktop status bar still says 0.1.2. Extract into a new directory. You need glibc 2.39 or newer, native Wayland or X11 libraries, Python 3 for measurement and Java 21 for the backend. No Git checkout or compilation is required.

## Measure startup and idle usage

Run `./test.sh` in the extracted folder. Leave the window idle for 21 seconds. The command prints memory and CPU measurements, saves a local JSON file and leaves the window open. Window mapping time is available on Hyprland, Sway and X11 with xdotool. No result is uploaded. This mode uses temporary settings.

## Try the reader

Run `./test.sh --launch` for a separate, persistent test profile. To use XWayland, run `./test.sh --launch --display-backend x11`. The launcher clears inherited backend and Zotero settings for the preview. It saves the test profile under the local state directory in `mnemosyne-preview/cc9340f`.

**Linux Secret Service is shared with the released desktop.** Leave the stored credential unchanged. Saving, replacing or removing a key changes that shared entry. Only use a library you intend to access.

1. Choose **Set up Zotero** and review the full path of the bundled `target/mnemosyne.jar`. Review your library settings before saving.
2. Start the backend and check Zotero. Choose a readable library, open a reference and select **Attachments**.
3. Choose **Read text** on a supported stored file. **Next chunk** continues within the same page. **Next page** advances the PDF. Use **Back** to return to the attachments and then the reference.
4. Choose **View BibTeX**. **Copy BibTeX** copies the entire entry, including text beyond a shortened preview.

This preview keeps the desktop read-only. The main release is available at [v0.1.2](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.2).
