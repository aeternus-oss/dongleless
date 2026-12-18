### Requirement: Translations live in Fluent files
Source: #42 S4
Tray strings SHALL live in `locales/<tag>/tray.ftl` for en, es, pt-BR, ru, fr, de, ja, it, pl, ko, zh-Hans and ro, with en as the reference.

#### Scenario: Every tag is complete
- WHEN a test lists `locales/`
- THEN it finds the 12 tags with their file and the keys of en

### Requirement: Language choice, else Windows
Source: #19 S2, #101 S4 S7
The tray SHALL use the Language choice (`HKCU\Software\Dongleless`, REG_SZ `Language`), reading `_` and `-` alike and ignoring case. An unknown, empty or unreadable value SHALL be ignored with a log warning. Without a usable choice, the tray SHALL follow the Windows display language. The startup log line SHALL say which of the two gave the language.

For the Windows display language, the tray SHALL pick the exact tag, then the base language, then a locale with the same base (Chinese only as zh-Hans for simplified), else en; missing keys fall back to en.

#### Scenario: Regional Portuguese
- WHEN there is no Language choice and the preferred list is pt-PT, en-US
- THEN the tray uses pt-BR

#### Scenario: Chosen language
- WHEN `Language` is `es` on English Windows
- THEN the tray is in Spanish and the log reads `language es (chosen)`

#### Scenario: Unknown choice
- WHEN `Language` is `xx`
- THEN the tray follows Windows and logs a warning

### Requirement: Translation files are validated
Source: #35 S7
Every `.ftl` SHALL parse, share the keys and placeables of en, and keep tray strings within 127 UTF-16 units.

#### Scenario: Dropped placeable
- WHEN a translation drops `{ $code }`
- THEN `cargo test` fails naming the file and key

### Requirement: Documentation is bilingual
Source: #19 S12, #105 S6 S7
`README.es.md` SHALL translate `README.md` and `docs/user-guide.es.md` SHALL translate `docs/user-guide.md`, with matching heading levels and each page opening with a language switcher.

#### Scenario: Switcher
- WHEN someone opens README.md
- THEN its first line links README.es.md

#### Scenario: Guide switcher
- WHEN someone opens docs/user-guide.md
- THEN its first line links user-guide.es.md

### Requirement: Compiled translations
Source: #84 S3
Translations SHALL be compiled into the program at build time with no Fluent runtime dependency, and an invalid ftl file SHALL fail the build.

#### Scenario: Syntax error
- WHEN a ftl file has a syntax error
- THEN the build fails naming the file

### Requirement: Plain-language documentation
Source: #84 S22, #105 S2 S5
Both READMEs SHALL offer the download and the install steps and link the privacy policy; the READMEs and the user guides SHALL keep hash checks optional and be fully translated.

#### Scenario: Spanish reader
- WHEN a reader follows README.es.md and docs/user-guide.es.md
- THEN every step is in Spanish

### Requirement: Language submenu in the tray
Source: #101 S5
The tray menu SHALL have a Language submenu just before Quit: "Same as Windows", then the 12 Locales by their own names, with the active entry checked.

#### Scenario: No Language choice
- WHEN the user opens the menu with no Language choice
- THEN "Same as Windows" is checked

### Requirement: Picking a language applies at once
Source: #101 S6
Picking a submenu entry SHALL save it as the Language choice ("Same as Windows" deletes the value), and the menu, tooltip and notifications SHALL switch at once.

#### Scenario: Picking German
- WHEN the user picks Deutsch
- THEN the tooltip turns German without a restart

### Requirement: The README is a short landing page
Source: #105 S1 S2 S3
Each README SHALL open with the language switcher and a centered logo, tagline, badges and quick links, hold the sections What it does, Requirements, Install, Use, Risks, Documentation, Code signing policy, Contributing and License in that order, stay under 120 lines and leave the manual to the user guide.

#### Scenario: Section layout
- WHEN a test lists the `##` headings of README.md
- THEN they are exactly those sections in that order
