// Adds Normal / Half speed buttons under each tutorial video.
document.querySelectorAll("figure.tutorial").forEach((figure) => {
  const video = figure.querySelector("video");
  const row = document.createElement("div");
  row.className = "speed";
  row.append("Speed: ");
  [["Normal", 1], ["Half", 0.5]].forEach(([label, rate]) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = label;
    button.setAttribute("aria-pressed", String(rate === 1));
    button.addEventListener("click", () => {
      video.defaultPlaybackRate = rate;
      video.playbackRate = rate;
      row.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b === button)));
    });
    row.append(button);
  });
  figure.append(row);
});
