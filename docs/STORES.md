# The extension in the browser stores

It isn't in any store yet. This page has everything a submission needs.

## The package
```
python installer/extension.py store
```
makes `dist/CountLet-Extension-Store.zip` for the Chrome Web Store and Microsoft Edge Add-ons. For Firefox, use `CountLet-Extension-Firefox.zip`, which `installer/build.sh` makes.

A store gives the extension an ID of its own. **Before the store page is public**, add that ID to `CHROMIUM_IDS` in `crates/countlet-core/src/browser.rs` and release CountLet. An older CountLet doesn't answer an extension it doesn't know.

## Name and summary
**CountLet**

Track screen time by website in CountLet. Optionally add a usage summary to an AI chat you choose.

## Description
CountLet is a free timer and screen time app for Windows 11. This extension adds your websites to it.

- See your day: total time, the website in front, and what is left of its limit
- Set a daily limit for a website, start a target, or stop tracking a website
- Choose where the time on pages of the browser itself counts
- Let breaks and limits wait while you are in a call on a website you call with
- If you allow AI access in CountLet, put your usage into the message box of an AI chat. You can preview the text first. The site can read it as soon as you add it, even before you press Send.

You need the CountLet app for Windows 11. Without it, the extension does nothing.

Private by design: no account, no server, no analytics. Only the name of a website goes to CountLet on your computer, never the full address. Free and open source under the AGPL 3.0.

Category: Productivity. Language: English.

## Single purpose
Tells the CountLet app on the same computer which website is in front, so that the user can see and limit their screen time.

## Why each permission is needed
| Permission | Reason |
|---|---|
| `nativeMessaging` | To talk to the CountLet app on this computer. There is no other connection. |
| `tabs` | To know which website is in front and whether it plays sound, and to mute a website while its limit covers it. |
| `storage` | To keep the extension's own settings in the browser, such as its look and the list of AI chats. |
| `activeTab`, `scripting` | To put the text into the message box of an AI chat, only after the user presses **Add to chat** on that page. Firefox needs only `activeTab`. |

It asks for no access to websites in general, and loads no code from elsewhere.

## Data
- Handles: web history, as the names of websites. In a private window only that one is in use, and only if the user allows it.
- It goes to the CountLet app on the same computer. It isn't sent to the developer or to anybody else, sold, or used for anything but the purpose above. The only exception: with **Add to chat**, the user can put their usage into the message box of an AI website where the site can read it immediately. The extension checks the draft locally to confirm insertion.
- Privacy policy: [PRIVACY.md](../PRIVACY.md)

## Pictures
Use only pictures with made-up data. `cargo test -p countlet --test extension` checks the window of the extension in Edge without showing it.
