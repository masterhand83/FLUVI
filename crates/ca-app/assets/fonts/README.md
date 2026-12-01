# Bundled UI font

`Oxanium.ttf` is the variable-weight Oxanium font from Google Fonts:
<https://github.com/google/fonts/blob/main/ofl/oxanium/Oxanium%5Bwght%5D.ttf>

Source: <https://github.com/sevmeyer/oxanium>

License: SIL Open Font License 1.1, included in `OFL-Oxanium.txt`.
The native app embeds static instances: `Oxanium-Medium.ttf` (weight 500) for
UI text and `Oxanium-SemiBold.ttf` (weight 600) for section titles.
Map-label fonts remain independent. No font download is needed at runtime.

Regenerate the instances from the unchanged variable source with FontTools:

```sh
uv tool run --from fonttools fonttools varLib.instancer Oxanium.ttf wght=500 --update-name-table --output Oxanium-Medium.ttf
uv tool run --from fonttools fonttools varLib.instancer Oxanium.ttf wght=600 --update-name-table --output Oxanium-SemiBold.ttf
```

The egui registration applies a size-relative vertical offset to center
Oxanium's visible letters in its line box, which includes a 250-unit line gap.
The original font file is not modified.
