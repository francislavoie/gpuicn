// The 3D blocks on the front page: 1,024 of them build the logo, then run down
// the page as a plaited thread and knit what each section shows. The code is
// shared by the Karya Labs sites and served from karyalabs.dev/stage/
// (karyalabs/karyalabs.dev, src/stage). It loads once the page is idle, and not
// with reduced motion, data saving, or neither WebGPU nor WebGL 2; without it
// every picture is simply there.
const STAGE = "/stage/1/stage.js"
const KEY = "karya-motion"
const root = document.documentElement
const button = document.querySelector<HTMLButtonElement>("[data-motion]")
const still = document.querySelector<HTMLImageElement>("[data-still]")
const saver = (navigator as Navigator & { connection?: { saveData?: boolean } }).connection?.saveData

if (
  button &&
  !matchMedia("(prefers-reduced-motion: reduce)").matches &&
  ("gpu" in navigator || "WebGL2RenderingContext" in window)
) {
  let stage: { stop(into?: Element): void } | undefined
  const show = (on: boolean) => {
    button.hidden = false
    button.setAttribute("aria-label", on ? "Pause motion" : "Play motion")
  }
  // The live board can't be read back, so its picture on the hub stands in.
  const picture = () => {
    if (still) still.src = `/shots/gpuicn-${root.dataset.theme === "dark" ? "dark" : "light"}.webp`
  }
  // The blocks come out of the control they are paused with. Unasked, they do so
  // only where that doesn't cross the words: at the top of the page, with the
  // logo beside them.
  const start = async (pressed = false) => {
    picture()
    try {
      stage = (await import(/* @vite-ignore */ STAGE)).start(pressed || (scrollY < innerHeight && innerWidth >= 960) ? button : undefined)
    } catch {
      return
    }
    show(true)
  }
  const wanted = () => {
    try {
      return localStorage.getItem(KEY) !== "off"
    } catch {
      return true
    }
  }
  // Blocks on their way from the hub or Matty, which don't wait.
  const coming = () => {
    try {
      return !!sessionStorage.getItem("karya-blocks")
    } catch {
      return false
    }
  }
  if (!wanted()) show(false)
  else if (coming()) start()
  else if (!saver) {
    const soon = () =>
      "requestIdleCallback" in window ? requestIdleCallback(() => start(), { timeout: 1200 }) : setTimeout(start, 200)
    if (document.readyState === "complete") soon()
    else window.addEventListener("load", soon, { once: true })
  }
  button.addEventListener("click", () => {
    try {
      localStorage.setItem(KEY, stage ? "off" : "on")
    } catch {
      // The choice lasts for this page.
    }
    if (stage) {
      stage.stop(button)
      stage = undefined
      show(false)
    } else {
      show(true)
      start(true)
    }
  })
  new MutationObserver(() => {
    if (!stage) return
    picture()
    document.dispatchEvent(new Event("stage:theme"))
  }).observe(root, { attributes: true, attributeFilter: ["data-theme"] })
}
