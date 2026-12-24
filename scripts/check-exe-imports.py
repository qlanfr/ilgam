#!/usr/bin/env python3
# 윈도우 실행 파일(PE)이 켜질 때 찾는 DLL 이름을 적고, 깨끗한 윈도우에 없는 Visual C++ 런타임 DLL이 있으면 실패한다.
# 그런 DLL을 찾는 exe는 "Visual C++ 재배포 가능 패키지"를 깔지 않은 PC에서 "MSVCP140.dll을 찾을 수 없습니다"라며 켜지지 않는다.
# 런타임을 실행 파일 안에 넣는 설정은 .cargo/config.toml(+crt-static)에 있고, 이 스크립트는 빌드된 파일에 그 설정이 실제로 적용됐는지 본다.
# api-ms-win-crt-*.dll(윈도우에 들어 있는 UCRT)과 kernel32.dll 같은 윈도우 DLL은 괜찮다.
# 표준 라이브러리만 쓴다. 종료 코드: 0 통과, 1 금지된 DLL을 찾음, 2 파일을 읽지 못함.
# 사용법: python scripts/check-exe-imports.py <exe>
import fnmatch
import struct
import sys

# 깨끗한 윈도우에 없는 DLL(대소문자를 가리지 않는다). ucrtbased.dll은 디버그용 UCRT다.
FORBIDDEN = ("msvcp*.dll", "vcruntime*.dll", "vcomp*.dll", "concrt*.dll", "msvcr*.dll", "ucrtbased.dll")
# 위 무늬에 걸리지만 윈도우에 들어 있는 DLL.
IN_WINDOWS = ("msvcrt.dll", "msvcp_win.dll", "msvcp110_win.dll", "msvcp60.dll")


class BadFile(Exception):
    pass


def is_forbidden(dll):
    name = dll.lower()
    return name not in IN_WINDOWS and any(fnmatch.fnmatchcase(name, pattern) for pattern in FORBIDDEN)


def imported_dlls(data):
    """가져오기 표와 지연 가져오기 표에 적힌 (DLL 이름, 지연 여부) 목록."""

    def num(fmt, at):
        try:
            return struct.unpack_from(fmt, data, at)[0]
        except struct.error:
            raise BadFile(f"파일이 중간에 끊겼습니다(위치 {at:#x})") from None

    def u16(at):
        return num("<H", at)

    def u32(at):
        return num("<I", at)

    if data[:2] != b"MZ":
        raise BadFile("MZ로 시작하지 않습니다")
    pe = u32(0x3C)
    if data[pe:pe + 4] != b"PE\0\0":
        raise BadFile("PE 서명이 없습니다")
    section_count = u16(pe + 6)
    optional_size = u16(pe + 20)
    opt = pe + 24
    magic = u16(opt)
    if magic == 0x10B:  # PE32 (32비트)
        image_base = u32(opt + 28)
        dirs = opt + 96
    elif magic == 0x20B:  # PE32+ (64비트): 주소 칸들이 8바이트라 데이터 디렉터리가 16바이트 뒤에 있다
        image_base = num("<Q", opt + 24)
        dirs = opt + 112
    else:
        raise BadFile(f"알 수 없는 형식입니다(magic {magic:#x})")
    headers_size = u32(opt + 60)
    dir_count = u32(dirs - 4)

    # 섹션 표: (메모리 주소, 메모리 크기, 파일 안 크기, 파일 안 위치)
    sections = []
    table = opt + optional_size
    for i in range(section_count):
        at = table + 40 * i
        sections.append((u32(at + 12), u32(at + 8), u32(at + 16), u32(at + 20)))

    def offset(rva):
        """메모리에 올렸을 때의 주소(RVA)를 파일 안 위치로 바꾼다."""
        for address, memory_size, file_size, file_at in sections:
            if address <= rva < address + max(memory_size, file_size):
                if rva - address >= file_size:
                    raise BadFile(f"RVA {rva:#x}는 파일에 들어 있지 않은 부분입니다")
                return file_at + (rva - address)
        if rva < headers_size:
            return rva
        raise BadFile(f"RVA {rva:#x}가 어느 섹션에도 없습니다")

    def name_at(rva):
        start = offset(rva)
        end = data.find(b"\0", start, start + 512)
        if end < 0:
            raise BadFile(f"DLL 이름이 끝나지 않습니다(위치 {start:#x})")
        return data[start:end].decode("ascii", "replace")

    def directory(index):
        """데이터 디렉터리의 index번째 표가 있는 파일 안 위치. 없으면 None."""
        if index >= dir_count:
            return None
        rva = u32(dirs + 8 * index)
        return offset(rva) if rva else None

    found = []
    # 1번: 가져오기 표. 항목(20바이트)의 이름 칸은 12, 주소 표 칸은 16에 있고, 둘 중 하나가 0이면 끝이다.
    at = directory(1)
    while at is not None and len(found) < 4096:
        name_rva, address_table = u32(at + 12), u32(at + 16)
        if name_rva == 0 or address_table == 0:
            break
        found.append((name_at(name_rva), False))
        at += 20
    # 13번: 지연 가져오기 표(처음 쓸 때 불러오는 DLL). 항목은 32바이트이고 이름 칸은 4에 있다.
    at = directory(13)
    while at is not None and len(found) < 4096:
        attributes, name_rva = u32(at), u32(at + 4)
        if name_rva == 0:
            break
        if not attributes & 1:  # 아주 오래된 형식은 RVA 대신 절대 주소를 적는다
            name_rva -= image_base
            if name_rva <= 0:
                raise BadFile("지연 가져오기 표의 주소가 올바르지 않습니다")
        found.append((name_at(name_rva), True))
        at += 32
    return found


def main(argv):
    for stream in (sys.stdout, sys.stderr):
        # 윈도우의 기본 출력 인코딩은 한글을 담지 못해 print가 실패할 수 있다. 줄마다 내보내 두 출력의 순서도 지킨다.
        try:
            stream.reconfigure(encoding="utf-8", errors="replace", line_buffering=True)
        except (AttributeError, ValueError):
            pass
    if len(argv) != 2:
        print("사용법: python scripts/check-exe-imports.py <exe>", file=sys.stderr)
        return 2
    path = argv[1]
    try:
        with open(path, "rb") as f:
            dlls = imported_dlls(f.read())
    except OSError as e:
        print(f"파일을 읽지 못했습니다: {path} ({e})", file=sys.stderr)
        return 2
    except BadFile as e:
        print(f"윈도우 실행 파일로 읽지 못했습니다: {path} ({e})", file=sys.stderr)
        return 2
    if not dlls:
        print(f"찾는 DLL이 하나도 없습니다. 파일을 잘못 읽은 것 같습니다: {path}", file=sys.stderr)
        return 2

    dlls = sorted(set(dlls), key=lambda d: (d[0].lower(), d[1]))
    bad = sorted({name for name, _ in dlls if is_forbidden(name)}, key=str.lower)
    print(f"{path}: 찾는 DLL {len(dlls)}개")
    for name, delayed in dlls:
        note = " (처음 쓸 때 불러옴)" if delayed else ""
        mark = "   <-- 깨끗한 윈도우에 없음" if is_forbidden(name) else ""
        print(f"  {name}{note}{mark}")
    if bad:
        print(f"실패: 깨끗한 윈도우에 없는 DLL을 찾습니다: {', '.join(bad)}", file=sys.stderr)
        print("이 실행 파일은 Visual C++ 재배포 가능 패키지가 없는 PC에서 켜지지 않습니다. .cargo/config.toml의 +crt-static 설정이 빌드에 적용됐는지 확인하세요.", file=sys.stderr)
        return 1
    print("통과: Visual C++ 런타임 DLL을 찾지 않습니다.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
