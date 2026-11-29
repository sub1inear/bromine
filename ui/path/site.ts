import { button, h } from "../shared/dom";
import type { SiteControls } from "../shared/site/host";
import { LIBRARIES, type Library } from "../shared/site/workspace";

const COPIED_TEXT = "Copied";
const COPY_FAILED_TEXT = "Could not copy; select the code and copy it by hand";
const NOTICE_MS = 2000;
const SWITCH_QUESTION =
  "Start over in another library? The current code is cleared, so copy it first if you need it.";
const PASTE_HINT = "Paste a route function, such as void autonomous() { ... }";

export interface SiteToolbar {
  readonly elements: readonly HTMLElement[];
}

export function siteToolbar(site: SiteControls, notice: (text: string) => void): SiteToolbar {
  const library = h("select", {
    class: "dropdown",
    attrs: { "aria-label": "Library", title: "Library the code is written for" },
  });
  for (const each of LIBRARIES) {
    library.append(h("option", { attrs: { value: each.name } }, each.label));
  }
  library.value = site.library;
  library.addEventListener("change", () => {
    const chosen = LIBRARIES.find((each) => each.name === library.value)?.name;
    if (!chosen || chosen === site.library) {
      return;
    }
    if (site.code().trim() === "" || confirm(SWITCH_QUESTION)) {
      site.switchLibrary(chosen satisfies Library);
    } else {
      library.value = site.library;
    }
  });

  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  const show = (text: string): void => {
    notice(text);
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => {
      notice("");
    }, NOTICE_MS);
  };

  const copy = button(
    "Copy Code",
    "copy",
    () => {
      navigator.clipboard.writeText(site.code()).then(
        () => {
          show(COPIED_TEXT);
        },
        () => {
          show(COPY_FAILED_TEXT);
        },
      );
    },
    { primary: true, class: "small" },
  );

  const paste = button(
    "Paste Code",
    "clippy",
    () => {
      openPasteDialog(site);
    },
    { class: "small" },
  );

  return { elements: [library, paste, copy] };
}

function openPasteDialog(site: SiteControls): void {
  const text = h("textarea", {
    class: "input site-paste-text",
    attrs: { placeholder: PASTE_HINT, spellcheck: "false", "aria-label": "Code" },
  });
  text.value = site.code();
  const close = (): void => {
    dialog.remove();
  };
  const dialog = h(
    "div",
    { class: "site-dialog", attrs: { role: "dialog", "aria-label": "Paste code" } },
    h(
      "div",
      { class: "site-dialog-card" },
      h("h2", {}, "Paste Code"),
      h(
        "p",
        { class: "muted" },
        "Routes in this code open in the editor. It stays in this browser.",
      ),
      text,
      h(
        "div",
        { class: "site-open-actions" },
        button("Cancel", undefined, close),
        button(
          "Use This Code",
          "check",
          () => {
            site.paste(text.value);
            close();
          },
          { primary: true },
        ),
      ),
    ),
  );
  dialog.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      close();
    }
  });
  document.body.append(dialog);
  text.focus();
  text.select();
}
