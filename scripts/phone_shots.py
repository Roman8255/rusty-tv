"""Pictures of the phone remote: phone_shots.py <url> <token> <out-dir>."""
import sys

from playwright.sync_api import sync_playwright

url, token, out = sys.argv[1:4]

with sync_playwright() as p:
    browser = p.chromium.launch()
    page = browser.new_page(
        viewport={"width": 390, "height": 760},
        device_scale_factor=2,
        is_mobile=True,
        has_touch=True,
        color_scheme="dark",
    )
    page.goto(f"{url}#{token}")
    page.wait_for_selector("#app", state="visible")
    page.wait_for_function("document.getElementById('status').textContent !== 'Connecting'")
    for tab in ("remote", "trackpad", "keyboard"):
        page.click(f"[data-tab={tab}]")
        page.screenshot(path=f"{out}/phone-{tab}.png")
    browser.close()
