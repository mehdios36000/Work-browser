import { mountNerdStats } from "./nerd-stats";

const toastEl = document.getElementById("stats-toast") as HTMLDivElement;
let toastTimer: number | null = null;

function showToast(msg: string): void {
  toastEl.textContent = msg;
  toastEl.classList.remove("hidden");
  if (toastTimer !== null) {
    window.clearTimeout(toastTimer);
  }
  toastTimer = window.setTimeout(() => {
    toastEl.classList.add("hidden");
    toastTimer = null;
  }, 2200);
}

const root = document.getElementById("stats-root") as HTMLElement;
const controller = mountNerdStats(root, {
  mode: "window",
  onToast: showToast,
});

void controller.refresh();
controller.startPolling();

window.addEventListener("beforeunload", () => {
  controller.stopPolling();
});
