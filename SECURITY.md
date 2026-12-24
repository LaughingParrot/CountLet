# Security

## Report a problem

Please don't open a public issue. On the page of this repository, choose **Security**, then **Report a vulnerability**. Say what you found, how to repeat it and which version you use. Please leave out your own usage data.

Only the latest release gets fixes.

## What CountLet does to stay safe

- It opens no port. The only network connection is to GitHub, over HTTPS, to look for updates and load them, and only if the user allows it.
- An update is loaded only from the releases of this repository, must be newer, and must have the size and SHA-256 checksum that GitHub states. It is checked again right before it starts. Releases have no publisher signature yet, so this trusts GitHub and the account of the developer. If you prefer to check the origin yourself, leave automatic installation off and see [Proof of origin](docs/CODE_SIGNING.md).
- The browser extension and AI apps reach it only through programs on the same computer.
- It needs no administrator rights and installs for one user.
- Messages of the browser extension have a fixed form and a small size. Anything else is refused.
- AI apps can only read, and only after you allow it. The database is opened read-only for them.
- Windows libraries are loaded only from the folder of Windows.

Usage data isn't encrypted. Another program that runs under your Windows account could read it. [PRIVACY.md](PRIVACY.md) lists everything that is stored.
