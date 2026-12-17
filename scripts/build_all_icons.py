import os
import shutil
import subprocess
from PIL import Image, ImageDraw, ImageFilter, ImageChops

def create_mac_icon(emoji_path, mode="dark_glass"):
    """
    Generate a 1024x1024 macOS squircle app icon.
    mode: 'dark_glass' or 'pastel_cream'
    """
    canvas_size = 1024
    icon_size = 824
    radius = 185
    margin = (canvas_size - icon_size) // 2  # 100 px

    # 1. Base transparent canvas
    canvas = Image.new("RGBA", (canvas_size, canvas_size), (0, 0, 0, 0))

    # 2. Drop shadow under the squircle
    shadow_offset_y = 16
    shadow_blur = 24
    shadow_box = [
        margin + 6,
        margin + shadow_offset_y + 4,
        margin + icon_size - 6,
        margin + icon_size + shadow_offset_y
    ]
    
    shadow_layer = Image.new("RGBA", (canvas_size, canvas_size), (0, 0, 0, 0))
    shadow_draw = ImageDraw.Draw(shadow_layer)
    shadow_draw.rounded_rectangle(shadow_box, radius=radius, fill=(0, 0, 0, 90))
    shadow_layer = shadow_layer.filter(ImageFilter.GaussianBlur(shadow_blur))
    canvas.alpha_composite(shadow_layer)

    # 3. Supersampled Squircle Body (3x: 2472 x 2472)
    scale = 3
    sw, sh = icon_size * scale, icon_size * scale
    sr = radius * scale

    hr_body = Image.new("RGBA", (sw, sh), (0, 0, 0, 0))

    if mode == "dark_glass":
        # Deep translucent dark glass gradient
        top_color = (48, 52, 64)       # Deep slate charcoal
        bottom_color = (18, 20, 26)    # Dark glass night
    else:  # pastel_cream
        # Soft warm pastel cream / vanilla latte gradient
        top_color = (255, 252, 245)    # Warm cream white
        bottom_color = (240, 230, 218) # Soft pastel cream beige

    # Vertical gradient
    gradient = Image.new("RGBA", (sw, sh))
    g_draw = ImageDraw.Draw(gradient)
    for y in range(sh):
        t = y / float(sh - 1)
        r = int(top_color[0] * (1 - t) + bottom_color[0] * t)
        g = int(top_color[1] * (1 - t) + bottom_color[1] * t)
        b = int(top_color[2] * (1 - t) + bottom_color[2] * t)
        g_draw.line([(0, y), (sw, y)], fill=(r, g, b, 255))

    # Squircle mask
    hr_mask = Image.new("L", (sw, sh), 0)
    m_draw = ImageDraw.Draw(hr_mask)
    m_draw.rounded_rectangle([0, 0, sw - 1, sh - 1], radius=sr, fill=255)

    hr_body.paste(gradient, (0, 0), mask=hr_mask)

    # Center glow / ambient warmth
    glow = Image.new("RGBA", (sw, sh), (0, 0, 0, 0))
    gl_draw = ImageDraw.Draw(glow)
    cx, cy = sw // 2, int(sh * 0.48)
    max_r = int(sw * 0.45)

    if mode == "dark_glass":
        # Pastel cream ambient backlight in center
        for r_step in range(max_r, 0, -12):
            frac = 1.0 - (r_step / max_r)
            alpha = int(50 * (frac ** 1.6))
            gl_draw.ellipse(
                [cx - r_step, cy - r_step, cx + r_step, cy + r_step],
                fill=(255, 240, 215, alpha)
            )
    else:
        # Subtle ivory pearl radial light
        for r_step in range(max_r, 0, -12):
            frac = 1.0 - (r_step / max_r)
            alpha = int(70 * (frac ** 1.4))
            gl_draw.ellipse(
                [cx - r_step, cy - r_step, cx + r_step, cy + r_step],
                fill=(255, 255, 255, alpha)
            )

    glow = glow.filter(ImageFilter.GaussianBlur(30 * scale))
    hr_body = Image.alpha_composite(hr_body, glow)

    # Glass highlight rim stroke
    rim_width = 2.5 * scale
    rim_inner = Image.new("L", (sw, sh), 0)
    ri_draw = ImageDraw.Draw(rim_inner)
    ri_draw.rounded_rectangle(
        [rim_width, rim_width, sw - 1 - rim_width, sh - 1 - rim_width],
        radius=int(sr - rim_width),
        fill=255
    )
    rim_mask = ImageChops.subtract(hr_mask, rim_inner)

    # Stroke gradient: lighter on top, subtle on bottom
    stroke_layer = Image.new("RGBA", (sw, sh))
    s_draw = ImageDraw.Draw(stroke_layer)
    if mode == "dark_glass":
        s_top = (255, 255, 255, 120)
        s_bot = (255, 255, 255, 25)
    else:
        s_top = (255, 255, 255, 240)
        s_bot = (210, 195, 180, 100)

    for y in range(sh):
        t = y / float(sh - 1)
        r = int(s_top[0] * (1 - t) + s_bot[0] * t)
        g = int(s_top[1] * (1 - t) + s_bot[1] * t)
        b = int(s_top[2] * (1 - t) + s_bot[2] * t)
        a = int(s_top[3] * (1 - t) + s_bot[3] * t)
        s_draw.line([(0, y), (sw, y)], fill=(r, g, b, a))

    hr_body.paste(stroke_layer, (0, 0), mask=rim_mask)

    # Downscale body to 824x824
    body = hr_body.resize((icon_size, icon_size), Image.Resampling.LANCZOS)

    # 4. Emoji placement with soft natural shadow
    emoji = Image.open(emoji_path).convert("RGBA")
    emoji_target_size = 530
    emoji_resized = emoji.resize((emoji_target_size, emoji_target_size), Image.Resampling.LANCZOS)

    emoji_x = (icon_size - emoji_target_size) // 2
    emoji_y = (icon_size - emoji_target_size) // 2 + 4

    # Emoji shadow
    emoji_shadow = Image.new("RGBA", (icon_size, icon_size), (0, 0, 0, 0))
    emoji_alpha = emoji_resized.split()[3]
    
    if mode == "dark_glass":
        shadow_fill = (0, 0, 0, 150)
        shadow_blur_r = 18
        shadow_dy = 14
    else:
        shadow_fill = (120, 90, 60, 75)
        shadow_blur_r = 16
        shadow_dy = 12

    s_img = Image.new("RGBA", emoji_resized.size, shadow_fill)
    s_img.putalpha(emoji_alpha)
    emoji_shadow.paste(s_img, (emoji_x, emoji_y + shadow_dy), mask=emoji_alpha)
    emoji_shadow = emoji_shadow.filter(ImageFilter.GaussianBlur(shadow_blur_r))

    body.alpha_composite(emoji_shadow)
    body.paste(emoji_resized, (emoji_x, emoji_y), mask=emoji_resized)

    # Composite body onto canvas
    canvas.alpha_composite(body, (margin, margin))
    return canvas

def generate_all_icons(master_mode="dark_glass"):
    emoji_path = "emojis/grinning_face.png"
    if not os.path.exists(emoji_path):
        emoji_path = "emojis/smiling_face.png"

    icons_dir = "src-tauri/icons"
    os.makedirs(icons_dir, exist_ok=True)

    # 1. Generate master icons
    dark_glass = create_mac_icon(emoji_path, mode="dark_glass")
    pastel_cream = create_mac_icon(emoji_path, mode="pastel_cream")

    dark_glass.save(os.path.join(icons_dir, "icon_master_dark_glass.png"), "PNG")
    pastel_cream.save(os.path.join(icons_dir, "icon_master_pastel_cream.png"), "PNG")

    master = dark_glass if master_mode == "dark_glass" else pastel_cream
    master_path = os.path.join(icons_dir, "icon.png")
    master.save(master_path, "PNG")
    master.save(os.path.join(icons_dir, "1024x1024.png"), "PNG")

    print(f"Master icon saved ({master_mode}) to {master_path}")

    # 2. Generate required png sizes
    # 32x32.png
    master.resize((32, 32), Image.Resampling.LANCZOS).save(os.path.join(icons_dir, "32x32.png"), "PNG")
    # 128x128.png
    master.resize((128, 128), Image.Resampling.LANCZOS).save(os.path.join(icons_dir, "128x128.png"), "PNG")
    # 128x128@2x.png (256x256)
    master.resize((256, 256), Image.Resampling.LANCZOS).save(os.path.join(icons_dir, "128x128@2x.png"), "PNG")

    # Other square logos
    other_sizes = {
        "Square30x30Logo.png": (30, 30),
        "Square44x44Logo.png": (44, 44),
        "Square71x71Logo.png": (71, 71),
        "Square89x89Logo.png": (89, 89),
        "Square107x107Logo.png": (107, 107),
        "Square142x142Logo.png": (142, 142),
        "Square150x150Logo.png": (150, 150),
        "Square284x284Logo.png": (284, 284),
        "Square310x310Logo.png": (310, 310),
        "StoreLogo.png": (50, 50),
    }
    for filename, size in other_sizes.items():
        master.resize(size, Image.Resampling.LANCZOS).save(os.path.join(icons_dir, filename), "PNG")

    print("All PNG sizes updated.")

    # 3. Generate icon.ico
    ico_path = os.path.join(icons_dir, "icon.ico")
    master.save(
        ico_path,
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    )
    print(f"Windows icon saved to {ico_path}")

    # 4. Generate macOS icon.icns using iconutil
    iconset_dir = "/tmp/d-tok.iconset"
    if os.path.exists(iconset_dir):
        shutil.rmtree(iconset_dir)
    os.makedirs(iconset_dir, exist_ok=True)

    icns_specs = [
        ("icon_16x16.png", (16, 16)),
        ("icon_16x16@2x.png", (32, 32)),
        ("icon_32x32.png", (32, 32)),
        ("icon_32x32@2x.png", (64, 64)),
        ("icon_128x128.png", (128, 128)),
        ("icon_128x128@2x.png", (256, 256)),
        ("icon_256x256.png", (256, 256)),
        ("icon_256x256@2x.png", (512, 512)),
        ("icon_512x512.png", (512, 512)),
        ("icon_512x512@2x.png", (1024, 1024)),
    ]

    for fname, sz in icns_specs:
        master.resize(sz, Image.Resampling.LANCZOS).save(os.path.join(iconset_dir, fname), "PNG")

    icns_path = os.path.join(icons_dir, "icon.icns")
    subprocess.run(["iconutil", "-c", "icns", iconset_dir, "-o", icns_path], check=True)
    shutil.rmtree(iconset_dir)

    print(f"macOS icon bundle saved to {icns_path} (size: {os.path.getsize(icns_path)} bytes)")

if __name__ == "__main__":
    generate_all_icons(master_mode="dark_glass")
