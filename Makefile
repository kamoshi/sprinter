PHONY: appimage

UNAME := $(shell uname)

dev:
ifeq ($(UNAME), Linux)
	WEBKIT_DISABLE_DMABUF_RENDERER=1 deno task tauri dev
else
	deno task tauri dev
endif

appimage:
	NO_STRIP=true APPIMAGE_EXTRACT_AND_RUN=1 deno task tauri build --bundles appimage
