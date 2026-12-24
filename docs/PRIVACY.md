# Privacy

Lumotake has no account, no analytics and no upload. The app makes no network connection.

- **Recordings** stay in `%LOCALAPPDATA%\app.lumotake.desktop\library`, or where you move them. They are not encrypted. Anyone who can use your Windows account can open them.
- **Typing** is stored as a start and an end, such as "3.9 s to 6.4 s". The keys and their number are not stored. Shortcuts such as `Ctrl+S` are stored, only while recording, and can be switched off.
- **Text recognition** is the one built into Windows and runs on your PC. The text it finds is not stored. A cover keeps a masked hint such as `mi...@...`. Step names are words from your screen and are stored in the project.
- **Covers** are painted into exported videos and guide pictures. The original recording keeps showing everything.
- **The privacy check can miss things.** Look through the result before you publish.
- **The picker** shows small live pictures of your screens and windows, so you can choose one. They are not saved.
- **Logs** in the data folder hold technical messages. They contain no typing and no recording content.

Two things outside the app can use the network. The installer may download Microsoft's WebView2, and links in About open your browser when you click them.
