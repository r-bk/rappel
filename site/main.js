import { themes } from "./themes.js";

const byId = (id) => document.getElementById(id);
const still = matchMedia("(prefers-reduced-motion: reduce)");

const hero = byId("top");
const toggle = byId("toggle");

function hold(button, scene) {
    const press = () => scene.classList.add("pressed");
    const release = () => scene.classList.remove("pressed");
    button.addEventListener("pointerdown", press);
    button.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
            press();
        }
    });
    for (const name of ["pointerup", "pointerleave", "pointercancel", "keyup", "blur"]) {
        button.addEventListener(name, release);
    }
}

hold(toggle, hero);
toggle.addEventListener("click", () => {
    hero.classList.add("ready");
    const up = hero.classList.toggle("up");
    toggle.setAttribute("aria-expanded", String(!up));
});

async function copy(text) {
    try {
        await navigator.clipboard.writeText(text);
        return true;
    } catch {
        return false;
    }
}

for (const button of document.querySelectorAll(".copy")) {
    const text = button.parentElement.querySelector("code").textContent;
    button.addEventListener("click", async () => {
        button.textContent = (await copy(text)) ? "Copied" : "Select it";
        setTimeout(() => {
            button.textContent = "Copy";
        }, 1600);
    });
}

const enter = byId("enter");
const told = byId("told");
const room = told.cloneNode(true);
room.removeAttribute("id");
room.removeAttribute("role");
room.setAttribute("aria-hidden", "true");
room.className = "room";
told.after(room);
const install = byId("install");
hold(enter, install);
enter.addEventListener("click", async () => {
    const copied = await copy(byId("curl").textContent);
    told.textContent = copied
        ? "Copied. Paste it in a terminal of the session where you will use rappel, and press Enter there."
        : "The browser did not let the page copy. Select the command below.";
});

function inView(element) {
    const box = element.getBoundingClientRect();
    return box.bottom > 0 && box.top < innerHeight;
}

addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.ctrlKey || event.altKey || event.metaKey || !inView(told)) {
        return;
    }
    const focused = document.activeElement;
    if (focused !== document.body && inView(focused)) {
        return;
    }
    event.preventDefault();
    if (!event.repeat) {
        install.classList.add("pressed");
        enter.click();
    }
});
for (const name of ["keyup", "blur"]) {
    addEventListener(name, () => install.classList.remove("pressed"));
}

const LAYOUT = [
    [0, "Escape F1:2 F2 F3 F4 F5:6.5 F6 F7 F8 F9:11 F10 F11 F12 PrintScreen:15.25 ScrollLock Pause"],
    [1.25, "Backquote Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace::2 Insert:15.25 Home PageUp"],
    [2.25, "Tab::1.5 KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Backslash::1.5 Delete:15.25 End PageDown"],
    [3.25, "CapsLock::1.75 KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Enter::2.25"],
    [4.25, "ShiftLeft::2.25 KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash ShiftRight::2.75 ArrowUp:16.25"],
    [5.25, "ControlLeft::1.25 MetaLeft::1.25 AltLeft::1.25 Space::6.25 AltRight::1.25 MetaRight::1.25 ContextMenu::1.25 ControlRight::1.25 ArrowLeft:15.25 ArrowDown ArrowRight"],
];
const CASE = { width: 18.85, height: 6.85, edge: 0.3 };
const TYPES = {
    Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\",
    Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", Space: " ",
};
const NAMES = { Ctrl: "ControlLeft", Shift: "ShiftLeft", Super: "MetaLeft", Left: "ArrowLeft", Right: "ArrowRight" };

const board = byId("board");
const caps = new Map();
for (const [top, row] of LAYOUT) {
    let next = 0;
    for (const item of row.split(" ")) {
        const [code, at, size] = item.split(":");
        const left = at ? Number(at) : next;
        const width = size ? Number(size) : 1;
        next = left + width;
        const cap = document.createElement("i");
        const percent = (value) => `${(value * 100).toFixed(3)}%`;
        cap.style.left = percent((left + CASE.edge) / CASE.width);
        cap.style.top = percent((top + CASE.edge) / CASE.height);
        cap.style.width = percent(width / CASE.width);
        cap.style.height = percent(1 / CASE.height);
        cap.style.backgroundSize = `${percent(CASE.width / width)} ${percent(CASE.height)}`;
        cap.style.backgroundPosition = `${percent((left + CASE.edge) / (CASE.width - width))} ${percent((top + CASE.edge) / (CASE.height - 1))}`;
        cap.dataset.code = code;
        board.append(cap);
        caps.set(code, cap);
    }
}

const typed = byId("typed");
const big = byId("big");
const kdl = byId("kdl");
const ROOM = 14;

function show() {
    const letters = [...typed.value];
    const text = letters.slice(-ROOM).join("");
    if (letters.length > ROOM) {
        typed.value = text;
    }
    const cursor = document.createElement("b");
    cursor.textContent = "\u00a0";
    big.replaceChildren(text, cursor);
    big.style.setProperty("--cells", Math.max(10, [...text].length + 1));
}

function type(code) {
    const letter = TYPES[code] ?? code.match(/^(?:Key|Digit)(.)$/)?.[1].toLowerCase();
    if (code === "Backspace") {
        typed.value = [...typed.value].slice(0, -1).join("");
    } else if (letter) {
        typed.value += letter;
    }
    show();
}

function flash(cap) {
    cap.classList.add("on");
    setTimeout(() => cap.classList.remove("on"), 160);
}

typed.addEventListener("input", show);
typed.addEventListener("click", () => typed.setSelectionRange(typed.value.length, typed.value.length));
typed.addEventListener("focus", () => {
    if (typed.value === "Type here") {
        typed.value = "";
        show();
    }
});
board.addEventListener("pointerdown", (event) => event.preventDefault());
board.addEventListener("click", (event) => {
    const code = event.target.dataset.code;
    if (code) {
        if (typed.value === "Type here") {
            typed.value = "";
        }
        flash(caps.get(code));
        type(code);
    }
});
addEventListener("keydown", (event) => {
    caps.get(event.code)?.classList.add("on");
    const writes = event.key === "Backspace" || (event.key.length === 1 && event.key !== " ");
    if (writes && !event.ctrlKey && !event.altKey && !event.metaKey && event.target !== typed) {
        const box = byId("line").getBoundingClientRect();
        if (box.top >= 0 && box.bottom <= innerHeight) {
            typed.focus({ preventScroll: true });
        }
    }
});
addEventListener("keyup", (event) => caps.get(event.code)?.classList.remove("on"));
addEventListener("blur", () => {
    for (const cap of caps.values()) {
        cap.classList.remove("on");
    }
});

const studio = byId("type");

function press(buttons, picked) {
    for (const button of buttons) {
        button.setAttribute("aria-pressed", String(button === picked));
    }
}

const fonts = [...byId("fonts").children];
for (const button of fonts) {
    button.addEventListener("click", () => {
        press(fonts, button);
        const style = getComputedStyle(button);
        studio.style.setProperty("--face", `${style.fontFamily}, monospace`);
        studio.style.setProperty("--advance", style.getPropertyValue("--advance"));
        kdl.textContent = `appearance { font { family "${button.textContent}"; } }`;
    });
}

const ramp = byId("ramp");
const names = byId("names");
const chips = Object.entries(themes).map(([name, text]) => {
    const [background, foreground, ...colors] = text.split(" ").map((color) => `#${color}`);
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = name;
    button.addEventListener("click", () => {
        wear();
        kdl.textContent = `appearance { theme "${name}"; }`;
    });
    function wear() {
        press(chips, button);
        studio.style.setProperty("--bg", background);
        studio.style.setProperty("--fg", foreground);
        colors.forEach((color, index) => studio.style.setProperty(`--c${index}`, color));
    }
    return Object.assign(button, { wear });
});
ramp.append(...Array.from({ length: 16 }, (_, index) => {
    const cell = document.createElement("i");
    cell.style.background = `var(--c${index})`;
    return cell;
}));
names.append(...chips);
chips.find((chip) => chip.textContent === "gnome-light").wear();

for (const button of byId("binds").querySelectorAll("button")) {
    const chord = [...button.querySelectorAll("kbd")].map((key) => key.textContent);
    const codes = chord.map((key) => NAMES[key] ?? (key.length === 1 ? `Key${key}` : key));
    const light = (on) => () => {
        for (const code of codes) {
            caps.get(code).classList.toggle("held", on);
        }
        if (on) {
            kdl.textContent = button.dataset.action
                ? `keys { bind "${chord.join("+")}" { ${button.dataset.action}; } }`
                : "// The settings of your desktop hold this one.";
        }
    };
    for (const name of ["pointerenter", "focus"]) {
        button.addEventListener(name, light(true));
    }
    for (const name of ["pointerleave", "blur"]) {
        button.addEventListener(name, light(false));
    }
}

const pixels = byId("pixels");
const shot = byId("shot");
const lens = byId("lens");
const steps = [...pixels.querySelectorAll(".step")];
const brush = lens.getContext("2d", { alpha: false });
const LETTER = { x: 1377.5, y: 261.5, width: 14, height: 17 };
const CARDS = 126;
const FLOOR = "#1d1d20";
const FINE = "img/band-large.webp";
const fine = new Image();

const lamps = document.createElement("canvas");
lamps.width = 96;
lamps.height = 96;
const lamp = lamps.getContext("2d");
lamp.fillStyle = "#0b0b0d";
lamp.fillRect(0, 0, 96, 96);
["#ff4a3d", "#3dff62", "#4a6bff"].forEach((color, index) => {
    lamp.fillStyle = color;
    lamp.fillRect(index * 32 + 3, 4, 26, 88);
});

const between = (value, from, to) => Math.min(1, Math.max(0, (value - from) / (to - from)));
const ease = (value) => value * value * (3 - 2 * value);

function draw() {
    const box = pixels.getBoundingClientRect();
    if (box.bottom < 0 || box.top > innerHeight || !shot.complete || !shot.naturalWidth) {
        return;
    }
    const width = lens.clientWidth;
    const height = lens.clientHeight;
    const density = Math.min(devicePixelRatio, 2);
    if (lens.width !== Math.round(width * density) || lens.height !== Math.round(height * density)) {
        lens.width = Math.round(width * density);
        lens.height = Math.round(height * density);
    }
    const progress = between(-box.top, 0, box.height - innerHeight);
    const wide = width > 900;
    const near = wide
        ? { x: 0.7, y: 0.5, scale: Math.min((width * 0.42) / LETTER.width, (height * 0.82) / LETTER.height) }
        : { x: 0.5, y: 0.34, scale: Math.min((width * 0.8) / LETTER.width, (height * 0.52) / LETTER.height) };
    const part = wide ? 1 : 0.5;
    const far = { x: 0.5, y: wide ? 0.44 : 0.38, scale: Math.min((width * 0.95) / (shot.naturalWidth * part), (height * 0.8) / shot.naturalHeight) };
    const way = ease(between(progress, 0.16, 0.86));
    const scale = near.scale * (far.scale / near.scale) ** way;
    const share = (scale - near.scale) / (far.scale - near.scale);
    const from = { x: width * near.x - LETTER.x * near.scale, y: height * near.y - LETTER.y * near.scale };
    const to = { x: width * far.x - shot.naturalWidth * (1 - part / 2) * far.scale, y: height * far.y - (shot.naturalHeight / 2) * far.scale };
    const left = (from.x + (to.x - from.x) * share) * density;
    const top = (from.y + (to.y - from.y) * share) * density;
    const zoom = scale * density;

    brush.globalCompositeOperation = "source-over";
    brush.globalAlpha = 1;
    brush.fillStyle = FLOOR;
    brush.fillRect(0, 0, lens.width, lens.height);
    if (way === 1 || zoom < 1) {
        const dim = between(way, 0.8, 1);
        brush.fillStyle = "#06080c";
        brush.globalAlpha = dim;
        brush.fillRect(0, 0, lens.width, lens.height);
        brush.globalAlpha = 1;
    }
    brush.imageSmoothingEnabled = zoom < 3;
    brush.imageSmoothingQuality = "high";
    const x = Math.max(0, Math.floor(-left / zoom));
    const y = Math.max(0, Math.floor(-top / zoom));
    const columns = Math.min(shot.naturalWidth - x, Math.ceil(lens.width / zoom) + 2);
    const rows = Math.min(shot.naturalHeight - y, Math.ceil(lens.height / zoom) + 2);
    const place = [left + x * zoom, top + y * zoom, columns * zoom, rows * zoom];
    brush.drawImage(shot, x, y, columns, rows, ...place);
    if (fine.complete && fine.naturalWidth) {
        const more = fine.naturalWidth / shot.naturalWidth;
        brush.imageSmoothingEnabled = true;
        const cards = Math.min(CARDS - y, rows);
        if (cards > 0) {
            brush.drawImage(fine, x * more, y * more, columns * more, cards * more, place[0], place[1], place[2], cards * zoom);
        }
        brush.globalAlpha = between(zoom, 6, 3);
        brush.drawImage(fine, x * more, y * more, columns * more, rows * more, ...place);
        brush.globalAlpha = 1;
    }

    const glow = 1 - ease(between(progress, 0.05, 0.24));
    if (glow > 0) {
        const pattern = brush.createPattern(lamps, "repeat");
        pattern.setTransform(new DOMMatrix([zoom / 96, 0, 0, zoom / 96, left, top]));
        brush.globalCompositeOperation = "multiply";
        brush.globalAlpha = glow;
        brush.fillStyle = pattern;
        brush.fillRect(0, 0, lens.width, lens.height);
    }
    const step = progress < 0.3 ? 0 : progress < 0.66 ? 1 : 2;
    steps.forEach((item, index) => item.classList.toggle("on", index === step));
}

let queued = false;

function queue() {
    if (!queued) {
        queued = true;
        requestAnimationFrame(() => {
            queued = false;
            draw();
        });
    }
}

if (!still.matches) {
    pixels.classList.add("live");
    shot.loading = "eager";
    shot.addEventListener("load", queue);
    if (innerWidth > 900) {
        fine.addEventListener("load", queue);
        fine.src = FINE;
    }
    addEventListener("scroll", queue, { passive: true });
    addEventListener("resize", queue);
    queue();
} else {
    shot.src = FINE;
}
show();
