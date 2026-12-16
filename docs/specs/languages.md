### Requirement: Translations live in Fluent files
Source: #19 S1
Tray strings and installer messages SHALL live in `locales/<tag>/tray.ftl` and `installer.ftl` for en, es, pt-BR, ru, fr, de, ja, it, pl, ko, zh-Hans and ro, with en as the reference.

#### Scenario: Every tag is complete
- WHEN a test lists `locales/`
- THEN it finds the 12 tags with both files and the keys of en

### Requirement: Tray follows the Windows UI language
Source: #19 S2
The tray SHALL pick the exact tag, then the base language, then a locale with the same base (Chinese only as zh-Hans for simplified), else en; missing keys fall back to en.

#### Scenario: Regional Portuguese
- WHEN the preferred list is pt-PT, en-US
- THEN the tray uses pt-BR

### Requirement: Translation files are validated
Source: #19 S3
Every `.ftl` SHALL parse, share the keys and placeables of en, and keep tray strings within 127 UTF-16 units.

#### Scenario: Dropped placeable
- WHEN a translation drops `{ $code }`
- THEN pytest fails naming the file and key

### Requirement: Installer messages are generated
Source: #19 S4
`installer/messages.iss` SHALL be generated from `installer.ftl` and committed, using only official Inno Setup 7 languages (Romanian falls back to English).

#### Scenario: Stale messages
- WHEN `installer.ftl` changes without regenerating
- THEN pytest fails

### Requirement: Documentation is bilingual
Source: #19 S12
`README.es.md` SHALL translate `README.md`, both opening with a language switcher.

#### Scenario: Switcher
- WHEN someone opens README.md
- THEN its first line links README.es.md
