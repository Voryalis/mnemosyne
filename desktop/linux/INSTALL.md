# Mnemosyne Preview for Linux x86_64

Use Java 21 and glibc 2.39 or later. Close the older desktop first. Keep this folder in a permanent location and run `./launch.sh --install` once. That adds **Mnemosyne Preview** to your application menu and opens it. To launch without adding a shortcut, run `./launch.sh`.

The preview reads the existing desktop settings. Older releases can reject new preferences. The installer keeps the first copy of an existing regular `settings.json` as `settings.json.before-preview` in the same folder.

## One-time setup

1. Open **Overview**. If your libraries already appear, continue to step 2. Otherwise approve the bundled backend or review the JAR in **Setup**, save a read-scoped Zotero key and choose **Connect to Zotero**. Keep automatic start enabled in Settings.
2. Open **Connections → ChatGPT tunnel**. This option uses your existing trusted `mnemosyne` profile, its server command and an installed `tunnel-client`. Keep the server JAR referenced in that profile available. The tunnel receives the active Zotero key and library settings.
3. Enter the tunnel runtime key in the masked field and choose **Save and enable**. Linux Secret Service stores it separately from the Zotero key. If the key is already available, choose **Enable with existing key**.

After setup, open **Mnemosyne Preview** and keep it open while using ChatGPT. **Ready locally** checks the listener on port 8081. Ask ChatGPT to list your Zotero libraries through Mnemosyne to verify the whole connection. If another process already uses that port, Mnemosyne leaves it running.

**Disable tunnel** stops the desktop-owned tunnel and prevents automatic startup. Use **Forget stored key** to remove the saved runtime key.
