import os
import subprocess
from PIL import Image, ImageDraw, ImageFilter, ImageChops

def create_mac_icon(emoji_path, mode="dark_glass"):
    """
    Generate a 1024x1024 macOS app icon.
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
    shadow_draw.rounded_rectangle(shadow_box, radius=radius, fill=(0, 0, 0, 85))
    shadow_layer = shadow_layer.filter(ImageFilter.GaussianBlur(shadow_blur))
    canvas.alpha_composite(shadow_layer)

    # 3. Supersampled Squircle Body (3x supersample: 2472 x 2472)
    scale = 3
    sw, sh = icon_size * scale, icon_size * scale
    sr = radius * scale

    # High-res body image
    hr_body = Image.new("RGBA", (sw, sh), (0, 0, 0, 0))
    hr_draw = ImageDraw.Draw(hr_body)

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
            alpha = int(48 * (frac ** 1.6))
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
    rim_outer = hr_mask
    rim_inner = Image.new("L", (sw, sh), 0)
    ri_draw = ImageDraw.Draw(rim_inner)
    ri_draw.rounded_rectangle(
        [rim_width, rim_width, sw - 1 - rim_width, sh - 1 - rim_width],
        radius=int(sr - rim_width),
        fill=255
    )
    rim_mask = ImageChops.subtract(rim_outer, rim_inner)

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

if __name__ == "__main__":
    emoji_file = "emojis/grinning_face.png"
    if not os.path.exists(emoji_file):
        emoji_file = "emojis/smiling_face.png"

    dark_glass_icon = create_mac_icon(emoji_file, mode="dark_glass")
    dark_glass_icon.save("scripts/preview_dark_glass.png", "PNG")

    pastel_cream_icon = create_mac_icon(emoji_file, mode="pastel_cream")
    pastel_cream_icon.save("scripts/preview_pastel_cream.png", "PNG")

    print("Icons regenerated successfully!")
