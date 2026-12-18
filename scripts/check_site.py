#!/usr/bin/env python3
"""Check the static project site: links, anchors, headings, images and assets.

Runs on the Python standard library only. Exits non-zero and lists every
problem when the site structure is not valid.
"""

from __future__ import annotations

import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
INDEX = SITE / "index.html"

REQUIRED_SECTIONS = ("tools", "showcase", "verification", "project", "start")
REQUIRED_TOOL_IDS = (
    "plotforge",
    "plotforge-live",
    "mathtext",
    "geoproj",
    "numforge",
    "statforge",
    "learnforge",
    "python-bindings",
    "benchcmp",
)
REQUIRED_FILES = (
    "index.html",
    "tokens.css",
    "base.css",
    "style.css",
    "favicon.svg",
    "README.md",
    "data/README.md",
    "data/co2_mm_mlo.csv",
    "data/gistemp_glb.csv",
    "data/pendulum_peaks.csv",
    "data/penguins.csv",
)
FIGURE_STEMS = (
    "co2-seasonal-heatmap",
    "keeling-curve",
    "pendulum-damping",
    "penguin-bill-shape",
    "temperature-anomaly",
)
FIGURE_FILES = tuple(
    name
    for stem in FIGURE_STEMS
    for name in (f"figures/{stem}.svg", f"figures/{stem}.pdf", f"figures/{stem}-mobile.svg")
)
HEADING_TAGS = {"h1", "h2", "h3", "h4", "h5", "h6"}


class SiteParser(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.ids: set[str] = set()
        self.duplicate_ids: list[str] = []
        self.headings: list[tuple[int, str]] = []
        self.sections: list[tuple[str | None, str | None]] = []
        self.links: list[str] = []
        self.stylesheets: list[str] = []
        self.icons: list[str] = []
        self.images: list[dict[str, str | None]] = []
        self.sources: list[dict[str, str | None]] = []
        self.pictures: list[dict[str, list[dict[str, str | None]]]] = []
        self.html_lang: str | None = None
        self.title = ""
        self.meta_description = ""
        self._picture_stack: list[dict[str, list[dict[str, str | None]]]] = []
        self._heading: tuple[int, str] | None = None
        self._heading_text: list[str] = []
        self._in_title = False

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        self.handle_starttag(tag, attrs)

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        tag = tag.lower()
        values = dict(attrs)
        if tag == "html":
            self.html_lang = values.get("lang")
        if "id" in values and values["id"] is not None:
            if values["id"] in self.ids:
                self.duplicate_ids.append(values["id"])
            self.ids.add(values["id"])
        if tag == "title":
            self._in_title = True
        if tag == "meta" and values.get("name") == "description":
            self.meta_description = values.get("content") or ""
        if tag == "section":
            self.sections.append((values.get("id"), values.get("aria-labelledby")))
        if tag == "a" and values.get("href") is not None:
            self.links.append(values["href"] or "")
        if tag == "img":
            self.images.append(values)
            if self._picture_stack:
                self._picture_stack[-1]["imgs"].append(values)
        if tag == "source":
            self.sources.append(values)
            if self._picture_stack:
                self._picture_stack[-1]["sources"].append(values)
        if tag == "picture":
            entry: dict[str, list[dict[str, str | None]]] = {"sources": [], "imgs": []}
            self._picture_stack.append(entry)
        if tag == "link":
            rel = (values.get("rel") or "").split()
            if "stylesheet" in rel:
                self.stylesheets.append(values.get("href") or "")
            if "icon" in rel:
                self.icons.append(values.get("href") or "")
        if tag in HEADING_TAGS:
            self._heading = (int(tag[1]), values.get("id") or "")
            self._heading_text = []

    def handle_endtag(self, tag: str) -> None:
        tag = tag.lower()
        if tag == "title":
            self._in_title = False
        if tag == "picture" and self._picture_stack:
            self.pictures.append(self._picture_stack.pop())
        if tag in HEADING_TAGS and self._heading is not None:
            level, anchor = self._heading
            text = " ".join("".join(self._heading_text).split())
            self.headings.append((level, text))
            self._heading = None
            self._heading_text = []

    def handle_data(self, data: str) -> None:
        if self._in_title:
            self.title += data
        if self._heading is not None:
            self._heading_text.append(data)


def main() -> int:
    errors: list[str] = []

    for relative in REQUIRED_FILES + FIGURE_FILES:
        if not (SITE / relative).is_file():
            errors.append(f"missing required site file: site/{relative}")

    if not INDEX.is_file():
        print("site check failed:")
        for error in errors:
            print(f"  error: {error}")
        return 1

    html = INDEX.read_text(encoding="utf-8")
    parser = SiteParser()
    parser.feed(html)
    parser.close()

    if parser.html_lang != "en":
        errors.append("index.html must declare <html lang=\"en\">")
    if not parser.title.strip():
        errors.append("index.html needs a non-empty <title>")
    if not parser.meta_description.strip():
        errors.append("index.html needs a non-empty meta description")
    if parser.duplicate_ids:
        for duplicate in sorted(set(parser.duplicate_ids)):
            errors.append(f"duplicate id: {duplicate}")

    # Heading hierarchy: one h1, then no skipped levels.
    if not parser.headings:
        errors.append("index.html has no headings")
    else:
        levels = [level for level, _ in parser.headings]
        if levels.count(1) != 1:
            errors.append(f"expected exactly one h1, found {levels.count(1)}")
        if levels[0] != 1:
            errors.append("the first heading must be h1")
        for index in range(1, len(levels)):
            if levels[index] > levels[index - 1] + 1:
                previous = parser.headings[index - 1][1]
                current = parser.headings[index][1]
                errors.append(
                    f"heading level jumps from h{levels[index - 1]} ({previous!r}) "
                    f"to h{levels[index]} ({current!r})"
                )

    # Sections must be labelled and required anchors must exist.
    for section_id, labelled_by in parser.sections:
        if not section_id:
            errors.append("a <section> has no id")
        if not labelled_by:
            errors.append(f"section #{section_id or '?'} has no aria-labelledby")
        elif labelled_by not in parser.ids:
            errors.append(f"section #{section_id or '?'} aria-labelledby points to missing id #{labelled_by}")
    for required in REQUIRED_SECTIONS + REQUIRED_TOOL_IDS:
        if required not in parser.ids:
            errors.append(f"missing required id #{required}")

    # Relative and fragment links.
    local_links = 0
    linked_paths: set[str] = set()
    for href in parser.links:
        if not href:
            errors.append("empty <a href>")
            continue
        if href.startswith("#"):
            fragment = href[1:]
            if not fragment:
                errors.append("empty fragment link: #")
            elif fragment not in parser.ids:
                errors.append(f"fragment link #{fragment} has no matching id")
            else:
                local_links += 1
            continue
        parts = urlsplit(href)
        if parts.scheme in ("https", "mailto"):
            continue
        if parts.scheme == "http":
            errors.append(f"external link should use https: {href}")
            continue
        if parts.scheme:
            errors.append(f"unsupported link scheme: {href}")
            continue
        if parts.netloc or href.startswith("/"):
            errors.append(f"site link must be relative, not root-absolute: {href}")
            continue
        target = (SITE / parts.path).resolve()
        if not target.is_relative_to(SITE) or not target.exists():
            errors.append(f"local link target does not exist: {href}")
            continue
        if parts.fragment:
            if target != INDEX.resolve():
                errors.append(f"fragment on non-HTML local link: {href}")
            elif parts.fragment not in parser.ids:
                errors.append(f"link {href} points to missing id #{parts.fragment}")
                continue
        linked_paths.add(parts.path.removeprefix("./"))
        local_links += 1

    # Stylesheets, icons, images and picture sources.
    asset_references: set[str] = set()
    for href in parser.stylesheets:
        if href.startswith("https://"):
            continue
        if not href.startswith("./"):
            errors.append(f"stylesheet must use ./ path or https: {href!r}")
            continue
        asset_references.add(href.removeprefix("./"))
        if not (SITE / href.removeprefix("./")).is_file():
            errors.append(f"missing asset: {href}")
    for href in parser.icons:
        if not href.startswith("./"):
            errors.append(f"icon must use ./ path: {href!r}")
            continue
        asset_references.add(href.removeprefix("./"))
        if not (SITE / href.removeprefix("./")).is_file():
            errors.append(f"missing asset: {href}")
    if not parser.stylesheets:
        errors.append("index.html links no stylesheet")

    for image in parser.images:
        src = image.get("src")
        alt = (image.get("alt") or "").strip()
        if not src or not src.startswith("./"):
            errors.append(f"img src must use ./ path: {src!r}")
        else:
            asset_references.add(src.removeprefix("./"))
            if not (SITE / src.removeprefix("./")).is_file():
                errors.append(f"missing image: {src}")
        if not alt:
            errors.append(f"img has empty alt: {src!r}")
        if not image.get("width") or not image.get("height"):
            errors.append(f"img needs width and height: {src!r}")

    for source in parser.sources:
        srcset = source.get("srcset") or ""
        media = source.get("media") or ""
        if not srcset.startswith("./"):
            errors.append(f"source srcset must use ./ path: {srcset!r}")
        else:
            asset_references.add(srcset.removeprefix("./"))
            if not (SITE / srcset.removeprefix("./")).is_file():
                errors.append(f"missing source asset: {srcset}")
        if not media:
            errors.append(f"source for {srcset!r} has no media query")

    if len(parser.pictures) == 0:
        errors.append("no <picture> elements found for responsive figures")
    for number, picture in enumerate(parser.pictures, start=1):
        if not picture["sources"]:
            errors.append(f"picture {number} has no <source>")
        if len(picture["imgs"]) != 1:
            errors.append(f"picture {number} must contain exactly one <img>")
        if len(picture["sources"]) == 1 and len(picture["imgs"]) == 1:
            img_src = (picture["imgs"][0].get("src") or "").removeprefix("./")
            source_src = (picture["sources"][0].get("srcset") or "").removeprefix("./")
            if img_src.endswith(".svg"):
                expected = f"{img_src.removesuffix('.svg')}-mobile.svg"
                if source_src != expected:
                    errors.append(
                        f"picture {number} mobile source {source_src!r} does not match {img_src!r}"
                    )

    # Every committed figure must be referenced by the page.
    referenced = asset_references | linked_paths
    for relative in FIGURE_FILES:
        if relative not in referenced:
            errors.append(f"figure file is not referenced by the page: site/{relative}")

    if errors:
        print("site check failed:")
        for error in errors:
            print(f"  error: {error}")
        return 1

    print(
        "site check passed: "
        f"{len(parser.ids)} ids, {len(parser.headings)} headings, "
        f"{len(parser.images)} images, {len(parser.pictures)} picture sources, "
        f"{local_links} local links, {len(FIGURE_FILES)} figure files"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
