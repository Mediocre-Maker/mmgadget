const overlay = document.getElementById("boot-overlay");
const statusEl = document.getElementById("boot-status");
const errorEl = document.getElementById("boot-error");
const canvas = document.getElementById("gadget-canvas");

function showError(message) {
  errorEl.textContent = message;
  errorEl.classList.remove("hidden");
  statusEl.textContent = "Initialization failed";
}

async function detectGraphicsCapabilities() {
  let hasWebGpu = false;
  if (typeof navigator !== "undefined" && "gpu" in navigator && navigator.gpu) {
    try {
      const adapter = await navigator.gpu.requestAdapter();
      hasWebGpu = adapter !== null;
    } catch (_) {
      hasWebGpu = false;
    }
  }

  let hasWebGl2 = false;
  try {
    const probeCanvas = document.createElement("canvas");
    const gl2 = probeCanvas.getContext("webgl2");
    hasWebGl2 = gl2 !== null;
  } catch (_) {
    hasWebGl2 = false;
  }

  return { hasWebGpu, hasWebGl2 };
}

function sizeCanvasToViewport() {
  if (!canvas) return;
  canvas.style.width = "100%";
  canvas.style.height = "100%";
}

async function boot() {
  sizeCanvasToViewport();
  window.addEventListener("resize", sizeCanvasToViewport);

  const caps = await detectGraphicsCapabilities();
  if (!caps.hasWebGpu && !caps.hasWebGl2) {
    showError(
      "Neither WebGPU nor WebGL2 is available in this browser context. " +
        "Please open this app in a browser with hardware/software WebGPU or WebGL2 enabled."
    );
    return;
  }

  const backendDir = caps.hasWebGpu ? "webgpu" : "webgl2";
  const backendLabel = caps.hasWebGpu ? "WebGPU" : "WebGL2";
  statusEl.textContent = `Loading WASM bundle (${backendLabel})...`;

  let mod;
  try {
    mod = await import(`./pkg/${backendDir}/so101_web.js`);
    await mod.default({ module_or_path: `./pkg/${backendDir}/so101_web_bg.wasm` });
  } catch (err) {
    showError(`Failed to load ${backendLabel} WASM module: ${err}`);
    return;
  }

  statusEl.textContent = `Starting Bevy 0.20.1 digital twin (${backendLabel})...`;

  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      overlay.classList.add("hidden");
    });
  });

  try {
    mod.start_so101_app("#gadget-canvas", window.location.search || "");
  } catch (err) {
    const msg = String(err || "");
    // winit on wasm32 uses a sentinel exception for control flow handoff — not an error.
    if (!msg.includes("Using exceptions for control flow")) {
      overlay.classList.remove("hidden");
      showError(`Runtime error: ${msg}`);
    }
  }
}

boot();
