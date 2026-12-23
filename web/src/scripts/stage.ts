// The 3D blocks on the front page: 1,024 of them build the logo, then run down
// the page as a plaited thread and knit what each section shows. The code is
// shared by the Karya Labs sites and served from karyalabs.dev/stage/
// (karyalabs/karyalabs.dev, src/stage). It loads once the page is idle, and not
// with reduced motion, data saving, or neither WebGPU nor WebGL 2; without it
// every picture is simply there.
interface Stats {
  engine: string
  blocks: number
  script: number
  asleep: boolean
}

const STAGE = "/stage/1/stage.js"
const KEY = "karya-motion"
const root = document.documentElement
const button = document.querySelector<HTMLButtonElement>("[data-motion]")
const meter = document.querySelector<HTMLElement>("[data-meter]")
const still = document.querySelector<HTMLImageElement>("[data-still]")
const saver = (navigator as Navigator & { connection?: { saveData?: boolean } }).connection?.saveData

if (
  button &&
  meter &&
  !matchMedia("(prefers-reduced-motion: reduce)").matches &&
  ("gpu" in navigator || "WebGL2RenderingContext" in window)
) {
  let stage: { stop(): void } | undefined
  const show = (on: boolean) => {
    button.hidden = false
    button.setAttribute("aria-pressed", String(on))
    button.querySelector("span")!.textContent = on ? "Motion on" : "Motion off"
    meter.hidden = !on
  }
  // The live board can't be read back, so its picture on the hub stands in.
  const picture = () => {
    if (still) still.src = `/shots/gpuicn-${root.dataset.theme === "dark" ? "dark" : "light"}.webp`
  }
  const start = async () => {
    picture()
    try {
      stage = (await import(/* @vite-ignore */ STAGE)).start()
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
      stage.stop()
      stage = undefined
      show(false)
    } else start()
  })
  new MutationObserver(() => {
    if (!stage) return
    picture()
    document.dispatchEvent(new Event("stage:theme"))
  }).observe(root, { attributes: true, attributeFilter: ["data-theme"] })

  let shown = 0
  document.addEventListener("stage:frame", (event) => {
    const s = (event as CustomEvent<Stats>).detail
    const now = performance.now()
    if (now - shown < 180 && !s.asleep) return
    shown = now
    const text = `${s.blocks.toLocaleString("en")} blocks on ${s.engine}, ${s.script.toFixed(1)} ms of script a frame. ${s.asleep ? "Asleep until you move." : "Drawing."}`
    if (meter.textContent !== text) meter.textContent = text
  })
}
