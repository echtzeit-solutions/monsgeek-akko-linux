PREFIX  := arm-none-eabi-
CC      := $(PREFIX)gcc
AS      := $(PREFIX)gcc
LD      := $(PREFIX)ld
OBJCOPY := $(PREFIX)objcopy
OBJDUMP := $(PREFIX)objdump

SHARED  := ../../../patch
SDK     := $(SHARED)/at32f405_sdk
CFLAGS  := -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 \
           -Os -nostdlib -ffreestanding -Wall \
           -I$(SHARED) \
           -I$(SDK)/cmsis -I$(SDK)/drivers -I$(SDK)/usbotg_library \
           -DAT32F405RCT7 -DUSE_STDPERIPH_DRIVER -DUSE_OTG_DEVICE_MODE
ASFLAGS := -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 \
           -nostdlib -ffreestanding

LDSCRIPT := patch.ld
FIRMWARE := ../firmware_reconstructed.bin

# Ghidra symbol export / code generation. Names live in the Ghidra Server
# repository: rename there, check in, then `make generate`.
export GHIDRA
GHIDRA      ?= /opt/ghidra/support/analyzeHeadless
REPO        := monsgeek
PROGRAM     := firmware_reconstructed.bin
SYMBOLS     := symbols.json
SCRIPTS     := ../../../ghidra_scripts
EXPORT      := ../../../scripts/ghidra_export_symbols.sh
GENERATE    := ../../../scripts/generate_patch_files.py

# ── Framework-based build (hooks_gen.S + handlers.S + handlers.c) ────────
HOOK_OBJS := hooks_gen.o handlers.o handlers_c.o

.PHONY: all clean patch disasm symbols generate shellcode

all: hook.bin

# Generate stubs from hook definitions
hooks_gen.S: hooks.py $(SHARED)/hook_framework.py $(FIRMWARE)
	python3 hooks.py generate

%.o: %.S
	$(AS) $(ASFLAGS) -c $< -o $@

# C handlers — compiled separately to avoid name collision with handlers.S
handlers_c.o: handlers.c fw_v407.h
	$(CC) $(CFLAGS) -c handlers.c -o $@

hook.elf: $(HOOK_OBJS) $(LDSCRIPT) fw_symbols.ld
	$(LD) -T $(LDSCRIPT) -T fw_symbols.ld $(HOOK_OBJS) -o $@

hook.bin: hook.elf
	$(OBJCOPY) -O binary $< $@

disasm: hook.elf
	$(OBJDUMP) -d $<

# Apply trampolines to firmware
patch: hook.bin $(FIRMWARE)
	python3 hooks.py patch

# The repository can change without touching any local file, so always re-export.
symbols:
	$(EXPORT) $(REPO) $(PROGRAM) $(abspath $(SCRIPTS)) $(abspath $(SYMBOLS))

generate: symbols
	python3 $(GENERATE) $(SYMBOLS) -o . --header-name fw_v407.h

# ── SRAM shellcode (for userpic overflow PoC) ────────────────────────────
shellcode: shellcode_led.bin shellcode_dump.bin

shellcode_led.o: shellcode_led.c fw_v407_macro.h
	$(CC) $(CFLAGS) -c $< -o $@

shellcode_led.elf: shellcode_led.o shellcode.ld
	$(LD) -T shellcode.ld $< -o $@

shellcode_led.bin: shellcode_led.elf
	$(OBJCOPY) -O binary $< $@

# Firmware-backup peek server (poc_userpic_overflow.py --dump)
shellcode_dump.o: shellcode_dump.c fw_v407_macro.h
	$(CC) $(CFLAGS) -c $< -o $@

shellcode_dump.elf: shellcode_dump.o shellcode.ld
	$(LD) -T shellcode.ld $< -o $@

shellcode_dump.bin: shellcode_dump.elf
	$(OBJCOPY) -O binary $< $@
	@echo "Shellcode: $$(wc -c < $@) bytes"

shellcode-disasm: shellcode_led.elf
	$(OBJDUMP) -d $<

clean:
	rm -f $(HOOK_OBJS) hook.elf hook.bin hooks_gen.S ../firmware_patched.bin
	rm -f shellcode_led.o shellcode_led.elf shellcode_led.bin
