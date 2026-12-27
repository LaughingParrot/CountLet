# Support, exclusions, wording and licence

Approved on 2026-12-23.

## Exclusion rules
- Two lists, for apps and for websites, one rule per line, at most 1,000 lines.
- `shop.example`: the website and everything below it. `notes.exe`: one app. `*`: any text. `/regex/`: a regular
  expression. `! text`: a note. Capitals never matter. `||shop.example^` is read as `shop.example`.
- A faulty line is marked with its reason, and nothing can be saved until it is fixed. A rule that matches everything
  needs a confirmation.
- What was recorded earlier and matches is hidden at once. CountLet asks whether to delete it.
- Earlier exceptions become rules by themselves.
- Rules are never written to the log, a report or an answer to an AI app. They are in `settings.json`, unencrypted.

## Log
- `%LOCALAPPDATA%\CountLet\Logs\countlet.log`: time, version, component, code, number. The code comes from a fixed list,
  so no app, website, window title or path can get in. 14 days, under 1 MB. Never sent by itself.

## Failures
- Twelve components. Each known failure has a code, a title and an explanation.
- An alert tells once per problem and run, never over a full-screen app, unless the user turned this off. Since 1.1.0 the Alerts page decides how.

## Crashes
- A fault in Rust code, a fault that Windows reports, and an end without closing are told apart.
- The next start asks whether to send a report. The same crash is asked about at most once a day.
- An end by loss of power is only logged.

## Reports
- The user sees and can edit the whole text. User name, computer name, folders, email addresses, websites, other apps
  and network addresses are removed, also from what the user types, and CountLet says what it removed.
- CountLet itself sends nothing. It opens a ready-made issue on the project site, or copies the text.
- The address of the project site is `feedback::SITE`. Without one, only copying is offered.

## Licence
- AGPL 3.0 for everything that belongs to CountLet, with the terms in NOTICE (since 28 December 2026, before that
  GPL 3.0, and Apache 2.0 up to 25 December). Slint is used under GPL 3.0, which section 13 of both licences allows. Other libraries keep their own licences.
