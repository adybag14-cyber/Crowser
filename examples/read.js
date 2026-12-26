await page.goto("https://example.org/");
const title = await page.evaluate(() => document.title);
const links = await page.links();
return { title, links };
