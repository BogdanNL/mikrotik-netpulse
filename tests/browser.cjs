const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs");
(async () => {
  const browser = await chromium.launch({ headless: true, channel: "chrome" });
  try {
    const errors = [];
    for (const width of [1440, 390]) {
      const page = await browser.newPage({
        viewport: { width, height: width === 390 ? 844 : 1024 },
        hasTouch: width === 390,
        timezoneId: "America/New_York",
        locale: "ru-RU",
        colorScheme: "light",
      });
      page.on("pageerror", (err) => {
        errors.push(err.message);
        console.log(err.stack);
      });
      page.on("request", (req) => {
        if (
          !req.url().startsWith("http://127.0.0.1:8080/") &&
          !req.url().startsWith("blob:")
        )
          errors.push("external request");
      });
      await page.goto("http://127.0.0.1:8080/");
      await page.waitForSelector("#rows tr", { timeout: 5000 });
      await page.waitForTimeout(300);
      console.log(
        width,
        await page.locator("#status").textContent(),
        await page.locator("#total").innerText(),
      );
      await page.screenshot({
        path: "netpulse-" + width + ".png",
        fullPage: true,
      });
      assert(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth,
        ),
      );
      const checkPreferences = async (lang, dark) => {
        assert.match(
          await page.locator("footer").innerText(),
          /NetPulse v\d+\.\d+\.\d+/,
        );
        assert.equal(await page.locator("html").getAttribute("lang"), lang);
        assert.equal(await page.locator("html.dark").count(), Number(dark));
        assert.equal(
          await page.locator("#language [aria-pressed=true]").innerText(),
          lang.toUpperCase(),
        );
        assert.equal(
          await page.locator("h1").innerText(),
          lang === "en" ? "Traffic monitor" : "Мониторинг трафика",
        );
        assert.equal(
          await page.locator("#theme use").getAttribute("href"),
          dark ? "#sun" : "#moon",
        );
        assert(
          await page.evaluate(() =>
            [...document.querySelectorAll("[data-i18n], [data-column]")].every(
              (el) => el.textContent && !el.textContent.includes("undefined"),
            ),
          ),
        );
      };
      await checkPreferences("en", true);
      assert.equal(await page.locator("#period .active").innerText(), "Month");
      await page.click("[data-lang=ru]");
      await page.click("#theme");
      await checkPreferences("ru", false);
      await page.reload();
      await page.waitForSelector("#rows tr");
      await checkPreferences("ru", false);
      assert.equal(await page.locator("#period .active").innerText(), "Месяц");
      await page.click("#help");
      assert.equal(
        await page.locator("#about h2").innerText(),
        "Как читать данные",
      );
      await page.click("#about .close");
      await page.click("#theme");
      await page.click("#download");
      assert.equal(
        await page.locator("#download").getAttribute("aria-pressed"),
        "false",
      );
      await page.click("#download");
      await page.click('#period [data-p="hour"]');
      await page.waitForSelector('[data-p="hour"].active');
      const box = await page.locator("#graph").boundingBox();
      const y = box.y + 100;
      if (width === 390) await page.touchscreen.tap(box.x + 130, y);
      else await page.mouse.move(box.x + 130, y);
      await page.waitForSelector("#tip:not([hidden])", { timeout: 3000 });
      console.log(await page.locator("#tip").innerText());
      if (width === 1440) {
        const old = await page.locator("#clock").innerText();
        await page.waitForFunction(
          (t) => document.querySelector("#clock").innerText !== t,
          old,
          { timeout: 25000 },
        );
        assert.equal(await page.locator("#period .active").innerText(), "Час");
        await page.mouse.move(box.x + 53, y);
        await page.mouse.down();
        await page.mouse.move(box.x + box.width * 0.93, y, { steps: 10 });
        await page.mouse.up();
        await page.waitForSelector("#reset:not([hidden])", { timeout: 3000 });
        await page.click("#reset");
        await page.waitForSelector('[data-p="hour"].active');
      }
      await page.click("#units [data-i18n=gb]");
      await page.click("[data-lang=en]");
      await checkPreferences("en", true);
      assert.equal(await page.locator("#period .active").innerText(), "Hour");
      assert.equal(await page.locator("#units .active").innerText(), "GB");
      await page.click("#units [data-i18n=mb]");
      await page.click("#calendarBtn");
      assert.equal(
        await page.locator("#dateDialog h2").innerText(),
        "Choose date range",
      );
      await page.locator("#from").fill(await page.locator("#to").inputValue());
      await page.click(".submit");
      await page.waitForFunction(
        () => !document.querySelector("#period .active"),
      );
      for (const lang of ["en", "ru"]) {
        await page.click("[data-lang=" + lang + "]");
        const download = page.waitForEvent("download");
        await page.click("#csv");
        const content = fs
          .readFileSync(await (await download).path(), "utf8")
          .trim()
          .split("\r\n");
        assert.equal(
          content[0].split(";")[1],
          lang === "en" ? "Downloaded, MB" : "Скачано, МБ",
        );
        const csv = content
          .find((line) => line.startsWith(lang === "en" ? "Total;" : "Итого;"))
          .split(";");
        for (let i = 1; i <= 3; i++) {
          assert.match(csv[i], lang === "en" ? /^\d+\.\d{6}$/ : /^\d+,\d{6}$/);
          const raw = await page.locator("#total td").nth(i).innerText();
          const field =
            lang === "en"
              ? raw.replaceAll(",", "")
              : raw.replace(/\s/g, "").replace(",", ".");
          assert(
            Math.abs(Number(field) - Number(csv[i].replace(",", "."))) <
              0.00501,
          );
        }
      }
      await page.click("[data-lang=en]");
      await page.reload();
      await page.waitForSelector("#rows tr");
      await checkPreferences("en", true);
      await page.close();
    }
    assert.deepEqual(errors, []);
    console.log("Browser OK");
  } finally {
    await browser.close();
  }
})().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
