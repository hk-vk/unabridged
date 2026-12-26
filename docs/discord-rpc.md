# Discord Rich Presence Setup

Unabridged supports two zero-backend ways to share listening activity with Discord:

1. **Discord Account (OAuth2 PKCE + Headless Sessions — primary):** Works across **Discord Web, Mobile, and Desktop** without needing Discord Desktop running or any backend server/client secret. Uses the official Discord Social SDK PKCE flow (`openid sdk.social_layer_presence`) and refreshes presence via `/api/v10/users/@me/headless-sessions`.
2. **Local Discord Desktop IPC (automatic fallback):** If you don't sign in with Discord, Unabridged automatically falls back to Discord Desktop's local IPC socket (`discord-ipc-0..9` on macOS, Windows, and Linux).

## 1. Discord Application Configuration

The default Unabridged Application ID is already configured in `DEFAULT_APP_ID` (`1586066723709390850`). To point at a custom Discord app:

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) and click **New Application**.
2. Name it **Unabridged** (Discord displays this exact name in `"Listening to Unabridged"`).
3. Upload the full-bleed Unabridged app icon under **General Information → App Icon**, then copy the **Application ID**.
4. Under **OAuth2 → General**:
   - Enable **Public Client** (required for PKCE without a client secret).
   - Add Redirect URI: `http://127.0.0.1:42891/discord/callback`

## 2. Upload the Art Assets & Cover Image

Go to **Rich Presence → Art Assets** and upload:
- **Cover Image (1024×576):** `assets/discord/unabridged_invite_cover.png`
- **Rich Presence Assets (5 files from `assets/discord/`, keeping exact asset keys):**

| File | Asset Key | Used for |
| --- | --- | --- |
| `unabridged_icon_light.png` | `unabridged_icon_light` | Corner badge (Light app icon — default) |
| `unabridged_icon_dark.png` | `unabridged_icon_dark` | Corner badge (Dark app icon) |
| `unabridged_book_badge.png` | `unabridged_book_badge` | Corner badge (Small book icon) |
| `unabridged_paused.png` | `unabridged_paused` | Corner badge while paused |
| `unabridged_book_cover.png` | `unabridged_book_cover` | Fallback cover for local files without web art |

## 3. Override the Application ID (optional)

- **For quick local testing** (without editing code):
  ```sh
  UNABRIDGED_DISCORD_APP_ID=<your-application-id> cargo run -p better-audible
  ```
- **For release builds:** set `DEFAULT_APP_ID` in `crates/app/src/discord.rs`.

## 4. Verify in Discord

1. In Discord (Web, Mobile, or Desktop), make sure **User Settings → Activity Privacy → Share your detected activities with others** is enabled.
2. Open Unabridged → **Settings → Discord**:
   - Click **Connect Discord** to sign in via browser (works everywhere, including Discord Web), **or**
   - Just toggle **Share listening activity** on with Discord Desktop open to use local IPC.
3. Play any audiobook — the status dot turns green and your Discord profile shows:
   - **Header:** `Listening to Unabridged`
   - **Line 1:** Book title (clickable → the book's page at `unabridged.hari.works/listening`)
   - **Line 2:** Author
   - **Line 3:** Current chapter
   - **Line 4:** Speed-adjusted live progress bar
   - **Button:** `Get Unabridged` *(note: Discord disables clicking your own buttons; verify click-through with a second account or a friend)*
4. Click **Disconnect** — sharing turns off, the status goes away, and Unabridged is gone from Discord's **User Settings → Authorized Apps**.
