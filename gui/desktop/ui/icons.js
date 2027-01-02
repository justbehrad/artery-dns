// Line icons on a 24 x 24 grid.
const paths = {
  home: "M4 11.5 12 4l8 7.5M6.5 10v9.5h11V10",
  globe: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17ZM3.5 12h17M12 3.5c-5.5 5-5.5 12 0 17 5.5-5 5.5-12 0-17Z",
  rules: "M6 4v16M6 8h8a3 3 0 0 1 3 3v9M14.5 17.5 17 20l2.5-2.5",
  activity: "M3.5 12.5h4l2.5-7 4.5 13 2.5-6h3.5",
  gear: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6ZM19 12c0 .5 0 .9-.1 1.3l2 1.6-2 3.4-2.4-.9c-.7.5-1.4.9-2.2 1.2L14 21h-4l-.4-2.4c-.8-.3-1.5-.7-2.2-1.2l-2.4.9-2-3.4 2-1.6a7 7 0 0 1 0-2.6L3 9.1l2-3.4 2.4.9c.7-.5 1.4-.9 2.2-1.2L10 3h4l.3 2.4c.8.3 1.6.7 2.2 1.2l2.4-.9 2 3.4-2 1.6c.1.4.1.8.1 1.3Z",
  power: "M12 3.5v8M7.2 6.5a7.5 7.5 0 1 0 9.6 0",
  down: "M12 5v14M6 13l6 6 6-6",
  up: "M12 19V5M6 11l6-6 6 6",
  clock: "M12 7.5v5l3 2M12 4a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17ZM9.5 2h5",
  copy: "M9 9h10.5v10.5H9ZM5.5 15H4.5V4.5H15v1",
  plus: "M12 5v14M5 12h14",
  close: "m6 6 12 12M18 6 6 18",
  trash: "M5 7h14M10 7V4.5h4V7M7 7l.8 12.5h8.4L17 7M10.5 11v5M13.5 11v5",
  edit: "m5 19 .8-4L15.5 5.3l3.2 3.2L9 18.2ZM13.5 7.3l3.2 3.2",
  share: "M14 5h5v5M19 5l-8 8M10.5 6H5v13h13v-5.5",
  server: "M5 4.5h14v6H5ZM5 13.5h14v6H5ZM8.5 7.5h.01M8.5 16.5h.01",
  link: "M10 14a4 4 0 0 0 5.7 0l3-3A4 4 0 0 0 13 5.3l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3A4 4 0 0 0 11 18.7l1-1",
  search: "M10.5 4.5a6 6 0 1 0 0 12 6 6 0 0 0 0-12ZM15 15l5 5",
  check: "m5 12.5 4.5 4.5L19 7.5",
  warn: "M12 4 3 19.5h18ZM12 10v4.5M12 17v.01",
  chevron: "m9 6 6 6-6 6",
  folder: "M3.5 6.5h6l2 2h9v10h-17Z",
};

export function icon(name) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", paths[name]);
  svg.append(path);
  return svg;
}
