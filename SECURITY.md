# Security

## Report a problem

Please don't open a public issue. On the page of this repository, choose **Security**, then **Report a vulnerability**. Say what you found, how to repeat it and which version you use. Please leave out your own usage data.

Only the latest release gets fixes.

## What CountLet does to stay safe

- It opens no network connection and no port. The browser extension and AI apps reach it only through programs on the same computer.
- It needs no administrator rights and installs for one user.
- Messages of the browser extension have a fixed form and a small size. Anything else is refused.
- AI apps can only read, and only after you allow it. The database is opened read-only for them.
- Windows libraries are loaded only from the folder of Windows.

Usage data isn't encrypted. Another program that runs under your Windows account could read it. [PRIVACY.md](PRIVACY.md) lists everything that is stored.
