// Drive the rendered canvas with native browser input. Run from the repository root.
const { chromium } = require(process.env.PD_MAP_PLAYWRIGHT);
const fs = require("node:fs");
const path = require("node:path");
const http = require("node:http");

async function main() {
    const sequence = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
    const output = process.argv[3];
    fs.mkdirSync(output, { recursive: true });
    const root = path.resolve("web/dist");
    const server = http.createServer((req, res) => {
        const name = new URL(req.url, "http://localhost").pathname;
        const file = path.resolve(root, "." + (name === "/" ? "/index.html" : name));
        if (!file.startsWith(root + path.sep) || !fs.statSync(file, {throwIfNoEntry:false})?.isFile()) {
            res.writeHead(404).end();
            return;
        }
        const types = {".js":"text/javascript", ".wasm":"application/wasm", ".html":"text/html",
                       ".ttf":"font/ttf", ".css":"text/css"};
        res.setHeader("Content-Type", types[path.extname(file)] || "application/octet-stream");
        fs.createReadStream(file).pipe(res);
    });
    await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
    let browser;
    try {
        browser = await chromium.launch({channel:"chrome", headless:true,
                             args:["--enable-unsafe-swiftshader", "--use-angle=swiftshader",
                                   "--force-device-scale-factor=" + sequence.scale]});
        const page = await browser.newPage({viewport:sequence.viewport, deviceScaleFactor:sequence.scale});
        const errors = [];
        page.on("pageerror", e => errors.push(e.message));
        await page.goto("http://127.0.0.1:" + server.address().port);
        await page.waitForFunction(() => document.querySelector("#pd-canvas").getContext("webgl2") &&
                                         document.querySelector("#pd-canvas").width >= window.innerWidth);
        await page.waitForTimeout(1500);
        for (const [action, ...args] of sequence.steps) {
            switch (action) {
                case "click": await page.mouse.click(...args); break;
                case "hold": await page.keyboard.down(args[0]); break;
                case "release": await page.keyboard.up(args[0]); break;
                case "key": await page.keyboard.press(args[0]); break;
                case "text": await page.keyboard.type(args[0]); break;
                case "move": await page.mouse.move(...args); break;
                case "down": await page.mouse.down({button:args[0]}); break;
                case "up": await page.mouse.up({button:args[0]}); break;
                case "wheel": await page.mouse.wheel(...args); break;
                case "size": await page.setViewportSize({width:args[0], height:args[1]}); break;
                case "wait": await page.waitForTimeout(args[0]); break;
                case "frame": await page.screenshot({path:path.join(output, args[0] + ".png")}); break;
                default: throw new Error("Unknown step " + action);
            }
            console.log(JSON.stringify([action, ...args]));
            await page.waitForTimeout(230);
        }
        const info = await page.evaluate(() => {
            const c = document.querySelector("#pd-canvas");
            return {gl:c.getContext("webgl2").getParameter(0x1F02), width:c.width, height:c.height,
                    dpr:window.devicePixelRatio, cssWidth:c.clientWidth, cssHeight:c.clientHeight,
                    fatal:!document.querySelector("#wasm-fatal-overlay").classList.contains("hidden")};
        });
        if (errors.length || info.fatal) throw new Error(JSON.stringify({errors,info}));
        console.log(JSON.stringify(info));
    } finally {
        await browser?.close();
        server.close();
    }
}
main().catch(error => {console.error(error); process.exitCode=1;});
