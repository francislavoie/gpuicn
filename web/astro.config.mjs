// @ts-check
import { writeFile } from "node:fs/promises"
import { defineConfig } from "astro/config"

const site = "https://karyalabs.dev"
const base = "/gpuicn"

// A static site: every page is plain HTML with inlined CSS, and the only
// client scripts are the small ones under src/scripts (theme, previews,
// search, copy buttons). Cloudflare serves web/dist as static assets; the
// site lives under /gpuicn on karyalabs.dev, so it builds into dist/gpuicn
// and links go through `u` (src/lib/base.ts).
export default defineConfig({
  site,
  base,
  integrations: [
    {
      name: "gpuicn-sitemap",
      hooks: {
        // Astro pages exclude copied demo assets, JSON endpoints and query variants.
        "astro:build:done": async ({ pages, dir }) => {
          const urls = pages
            .map(({ pathname }) => pathname.replace(/^\/+|\/+$/g, ""))
            .filter((path) => path !== "404")
            .map((path) => new URL(`${base}/${path ? path + "/" : ""}`, site).href)
            .sort()
          const entries = urls.map((url) => `  <url><loc>${url.replaceAll("&", "&amp;")}</loc></url>`)
          await writeFile(
            new URL("sitemap.xml", dir),
            `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${entries.join("\n")}
</urlset>
`
          )
        },
      },
    },
  ],
  outDir: "./dist/gpuicn",
  trailingSlash: "always",
  build: { inlineStylesheets: "always" },
  // Whitespace between Shiki's spans is code; keep it.
  compressHTML: false,
  devToolbar: { enabled: false },
})
