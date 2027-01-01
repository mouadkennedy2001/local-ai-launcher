# Bundled Offline Fonts

These woff2 subsets are bundled with the desktop app so Arabic and Latin text
render with zero network access (the WebView CSP blocks external font requests).

| File | Family | Subset | Weights |
| --- | --- | --- | --- |
| `IBMPlexSansArabic-Regular.woff2` | IBM Plex Sans Arabic | arabic | 400 |
| `IBMPlexSansArabic-Medium.woff2` | IBM Plex Sans Arabic | arabic | 500 |
| `IBMPlexSansArabic-SemiBold.woff2` | IBM Plex Sans Arabic | arabic | 600 |
| `IBMPlexSansArabic-Bold.woff2` | IBM Plex Sans Arabic | arabic | 700 |
| `Inter-Variable.woff2` | Inter | latin | 400–700 |
| `JetBrainsMono-Regular.woff2` | JetBrains Mono | latin | 400–500 |

Regenerate with `node scripts/fetch-fonts.mjs` (requires network access once).
`ui/styles.css` declares `@font-face` with system fallbacks, so the UI still
renders if a font file is missing.
