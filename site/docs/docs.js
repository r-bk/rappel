import { themes } from "../themes.js";

async function copy(button, text, label) {
    try {
        await navigator.clipboard.writeText(text);
        label.textContent = "Copied";
    } catch {
        label.textContent = "No access";
    }
    setTimeout(() => {
        label.textContent = button.dataset.label;
    }, 1600);
}

for (const block of document.querySelectorAll("main pre")) {
    const text = block.textContent;
    const button = document.createElement("button");
    button.type = "button";
    button.dataset.label = "Copy";
    button.textContent = "Copy";
    button.addEventListener("click", () => copy(button, text, button));
    block.append(button);
}

for (const item of document.querySelectorAll(".gallery li")) {
    const name = item.textContent;
    const [background, foreground, ...colors] = themes[name].split(" ").map((color) => `#${color}`);
    const button = document.createElement("button");
    const label = document.createElement("b");
    const ramp = document.createElement("span");
    button.type = "button";
    button.dataset.label = name;
    button.style.background = background;
    button.style.color = foreground;
    label.textContent = name;
    label.style.fontWeight = "inherit";
    ramp.append(...colors.map((color) => {
        const cell = document.createElement("i");
        cell.style.background = color;
        return cell;
    }));
    button.append(label, ramp);
    button.addEventListener("click", () => copy(button, `appearance theme="${name}"`, label));
    item.replaceChildren(button);
}
