# The website

Status: done.

## Why

The maintainer asked for a website of rappel on GitHub Pages (2026-12-28).
Until now the README was the only page about rappel, and it shows no
picture of it.

## What

One pull request:

1. **site: add the website of rappel.** One page in `site/`, plain HTML,
   CSS and JavaScript. Its theme is the keyboard and type:
   - The page opens on a keyboard in the dark. Its red `F12` key drops the
     terminal and pulls it up, and the terminal lights the keys.
   - One letter fills the screen, lamp by lamp. Scrolling pulls back until
     the whole terminal shows.
   - The reader types in large letters, in a font and a built-in theme of
     their choice, while the keys they press turn red on a keyboard. The
     list of the shortcuts lights the keys of each. While the large line
     shows, typing goes to it without a click on it first. The space bar
     alone still scrolls the page, until the first letter.
   - The cards of Claude Code show large, each with its list open, over the
     marks on the tabs.
   - The page ends on the `Enter` key, which copies the install command. A
     click presses it, and so does the reader's own `Enter` while the line
     that tells of the copy is in view, unless something else in view has
     the focus.
2. **app: test that the site shows every built-in theme.** The page takes
   the colors of the theme that the reader picks.
3. **app: test that the site shows the default shortcuts.** The page lists
   some of them with their keys.
4. **github: deploy the site to GitHub Pages.** A push to `main` that
   changes `site/` or `THIRD_PARTY_NOTICES.md` deploys it.

Another one, once the maintainer was happy with the page:

1. **site: coding: move the styles of every page to `base.css`.**
2. **site: add pages with the documentation.** Seven pages in `site/docs/`,
   with a page that lists them: the install, the first steps, the settings,
   the shortcuts and commands, the themes and fonts, the work in the
   terminal, and the system monitor with Claude Code. The front page links
   to them where it names what they explain.
3. **app: test that the site explains every setting**, with its default,
   **lists every shortcut**, with its action, and **names every theme**.

Then one that the maintainer asked for (2026-12-29):

1. **site: coding: add variables for the colors of the documentation.**
2. **site: follow the browser's light or dark setting in the
   documentation.** The front page stays dark.

Since the README had grown crowded (2026-12-29):

1. **site: add what only the README explained.**
2. **docs: point the README to the site for the install.**
3. **docs: add a picture of rappel to the README.**

With `rappel report` (2027-01-01):

1. **site: add a page about problems.** It takes over what the first steps
   said about a slow rappel.

Then one that the maintainer asked for (2026-12-31):

1. **docs: add the project status to the README.**

Then one with the new icons of rappel (2026-12-31):

1. **site: replace the icon with the tab-list descender.**

The address is `https://r-bk.github.io/rappel/`.

The first version of the page was a drawing of a cliff with a climber on a
rope. The maintainer found it childish and asked for the keyboard and type
instead (2026-12-28).

## Decisions

| Decision                                                  | Why                                                                                                                                                                                                                                         |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| No build step and no framework                            | The page is a handful of files, and `python3 -m http.server -d site` shows it as it will be                                                                                                                                                 |
| Nothing comes from another host                           | A visit tells nobody else about the reader. The `Content-Security-Policy` of the page forbids it                                                                                                                                            |
| The pictures of rappel are captures                       | They show what a user gets. The large letters are HTML, since the reader types them                                                                                                                                                         |
| The page binds no shortcut but `Enter`                    | The browser has a use for `F12` and the shortcuts. The keys turn red, and the browser still gets them. The browser has no use for `Enter` while nothing has the focus. Only letters without `Ctrl`, `Alt` or `Super` go to the large line   |
| The keyboard is pictures, not 3D in the browser           | It looks the same on every GPU and weighs less than a 3D library. A key turns red by showing its part of a second picture, where all keys are red                                                                                           |
| The front page is dark, except for the picked theme       | The light of the terminal on the keys shows only in the dark. The part in the theme starts with `gnome-light`, a default of rappel                                                                                                          |
| The documentation follows the browser, light or dark      | Its pages are for reading, and hold nothing that needs the dark. The pictures of rappel stay as they were taken                                                                                                                             |
| The page works without JavaScript                         | It then shows all its text and pictures, without the choices, the zoom and the copying. Readers who ask for reduced motion get no zoom either                                                                                               |
| The page follows `main`, not the releases                 | A fix of the page need not wait for a release. Between a merge and the next release the page may show a theme that the released rappel does not have yet                                                                                    |
| The notices are deployed too                              | The page holds the colors and the fonts of other projects, whose licenses ask that their notices go with them. `site/NOTICES.md` has those of the fonts, so that a release does not carry them. The link works only on the deployed page    |
| The documentation is HTML by hand too                     | A few pages need no generator, and one would bring a build step. The frame around the text is the same in each file                                                                                                                         |
| The settings page has words of its own                    | The comments of `rappel config defaults` are for a reader who has the file open. The page groups the settings by what they are about, and links to the pages that show their use. The test keeps the names and the defaults the same        |
| The documentation works without JavaScript                | A script adds the buttons that copy and the colors of the themes. The text, the links and the names of the themes are in the HTML                                                                                                           |
| A workflow deploys `site/`                                | The other way to publish takes a branch, with its root or `docs/` ([sources](https://docs.github.com/en/pages/getting-started-with-github-pages/configuring-a-publishing-source-for-your-github-pages-site)), and `docs/` holds these plans |

## The pictures

The pictures of rappel (`band`, `band-large`, `band-narrow`, `zoom`,
`glow`, `led`, `fill`, `pick`, `tabs`, `claude-usage` and
`claude-sessions` in `site/img`) are frames of rappel 0.27.0, or of `main`
soon after it, in an isolated GNOME Shell 50 of `rappel-harness`, with
Ubuntu Sans Mono. The cards in them have the theme `led`, except for `glow`
and `fill`, so that they look the same all over the page. They are taken
at scale 4, the highest that GNOME Shell offers there, so that they stay
sharp on a large or dense screen. `band` is `band-large` at half its size,
for the other screens. The browser takes the one with at least 1.5 times the
pixels that it shows, since a picture shown at about its own size looks
soft.

`zoom` is taken at scale 2, so that the pixels of the letter are large. It
has subpixel antialiasing and is stored without loss, since the page shows
its pixels. As the page pulls back, `band-large` takes its place. The cards
come from `band-large` all the way, since the two show other readings.

The font of `zoom`, `band` and `band-large` has 11.4 points, where the cells
have the same size at both scales. That of the others has 11 points.

The programs in them are real, except for Claude Code: the panes send the
status reports (OSC 7501) that it sends, and a script wrote the sessions
files and gave `rappel claude report` the limits and the subagents. The
names of the sessions and the numbers are made up. A script kept the CPU
and the disk busy for the graphs. The CPU card shows the 4 CPUs of the
container, and in `band`, `band-large`, `band-narrow` and `zoom` the disk
card shows the traffic of the container alone.

The picture of the README, `docs/img/rappel.webp`, is taken as `band` is,
from 0.28.0 and with the cards of Claude Code in place of the top programs.
It is stored without loss, which takes less space here.

The pictures of the keyboard are rendered in Blender from a model made for
the page, with a capture of rappel as the light of the screen. The legends
of the keys are set in Mona Sans.

`site/img/card.jpg` is the picture that a link to the page shows: the
opening of the page at 1200x630, without the links and with a line that says
what rappel is.

## Fonts

[Archivo](https://github.com/Omnibus-Type/Archivo) for the text, and the
monospace fonts that the reader picks from. All are cut down to the
characters of the page, and their licenses are next to them in
`site/fonts`. Fonts with a reserved name, such as IBM Plex Mono, are left
out: a cut down copy may not carry the name
([OFL FAQ](https://openfontlicense.org/ofl-faq/)).

## GitHub Pages

It is on for the repository, with GitHub Actions as its source, which the
workflow needs. Only `main` may deploy.

## Later

- A command that takes the pictures again for a new release.
