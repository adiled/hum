---
title: "site"
---

# site

The GitHub Pages source for [hum](https://github.com/adiled/hum): Astro
and Starlight, under a spacecraft theme.

## How it works

`scripts/sync-docs.mjs` walks the repo and takes every markdown file
outside `docs/`, `vendor/` and build output, except `AGENTS.md` and
`CLAUDE.md`. It rewrites their links to site URLs and writes them into
`src/content/docs/`, where the Astro build renders them. Each file
carries its own Starlight frontmatter, a `title` and an optional
`description`.

The sync runs on every `npm run dev` and `npm run build`, so editing a
markdown file in the repo is enough: the site picks the change up on the
next build.

## Local dev

```bash
cd site
npm install
npm run dev          # http://localhost:4321/hum/
```

## Deploy

A push to `main` runs `.github/workflows/pages.yml`, which builds the
site and publishes it to `https://adiled.github.io/hum/`.

## Adding a page

Add a markdown file to the repo with its frontmatter. Its place in the
repo is its place on the site, and the sidebar is built from that
layout: a directory's `README.md` is its overview.
