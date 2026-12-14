// Runs after every full `quarto render`: replaces ../docs with the freshly built site,
// because GitHub Pages serves the repository's docs/ folder.
// Quarto runs this with its own bundled Deno, so nothing extra needs installing.
const full = Deno.env.get("QUARTO_PROJECT_RENDER_ALL") === "1";

async function copyFolder(from: string, to: string) {
  await Deno.mkdir(to, { recursive: true });
  for await (const entry of Deno.readDir(from)) {
    const source = `${from}/${entry.name}`;
    const target = `${to}/${entry.name}`;
    if (entry.isDirectory) await copyFolder(source, target);
    else await Deno.copyFile(source, target);
  }
}

// Quarto heads every search result "PicCraft", because the pages set `pagetitle` rather than
// `title`. Use each page's own title, so that results show which page they come from.
async function nameSearchResults() {
  const file = "_site/search.json";
  const entries = JSON.parse(await Deno.readTextFile(file));
  for (const entry of entries) {
    const page = await Deno.readTextFile(`_site/${entry.href.split("#")[0]}`);
    const title = page.match(/<title>([^<]*)<\/title>/)?.[1].replace(/ \u2013 PicCraft$/, "");
    // The home page's title is too long for a phone.
    if (entry.href.split("#")[0] === "index.html") entry.title = "PicCraft home page";
    else if (title) entry.title = title.replaceAll("&amp;", "&");
  }
  await Deno.writeTextFile(file, JSON.stringify(entries, null, 2));
}

if (full) {
  await Deno.stat("_site/index.html"); // Stop here, leaving docs/ alone, if the build is missing.
  await nameSearchResults();
  await Deno.remove("../docs", { recursive: true }).catch((error) => {
    if (!(error instanceof Deno.errors.NotFound)) throw error;
  });
  await copyFolder("_site", "../docs");
  console.log("Updated ../docs");
}
