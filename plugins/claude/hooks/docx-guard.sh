#!/bin/sh
# stetdoc's guard for Claude Code: a PreToolUse hook that stops Claude from reading or writing a Word package (.docx,
# .docm, .dotx, .dotm) by other means than stetdoc, such as unzipping it and rewriting word/document.xml with a script.
# Such an edit is not a tracked change, and it can break the package.
#
# Claude Code passes the tool call as JSON on stdin. The script prints nothing and exits 0 to allow it, or explains on
# stderr and exits 2 to block it. It needs only sh and awk, never stetdoc, because the case it guards against is the
# one where stetdoc is missing. It allows every `stetdoc` command, and when it is unsure it allows: a missed command is
# better than a blocked stetdoc task. docs/agents.md lists what it blocks. STETDOC_GUARD=off in Claude Code's
# environment turns it off.

# Turned off, it still reads the tool call to the end: a hook that exits before its caller has written stdin leaves the
# caller with a broken pipe.
case "${STETDOC_GUARD:-}" in
off | 0 | false | no)
    cat >/dev/null
    exit 0
    ;;
esac

prog='
# Decodes a the escapes of a JSON string. The input has `\\` as \001 and `\"` as \002 already.
function unescape(s,   out, v, h) {
    gsub(/\\n/, "\n", s); gsub(/\\t/, "\t", s); gsub(/\\r/, "", s); gsub(/\\[bf]/, " ", s); gsub(/\\\//, "/", s)
    out = ""
    while (match(s, /\\u[0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f]/)) {
        h = tolower(substr(s, RSTART + 2, 4))
        v = 0
        for (k = 1; k <= 4; k++) v = v * 16 + index("0123456789abcdef", substr(h, k, 1)) - 1
        out = out substr(s, 1, RSTART - 1) ((v > 31 && v < 127) ? sprintf("%c", v) : (v == 10 ? "\n" : "?"))
        s = substr(s, RSTART + 6)
    }
    s = out s
    gsub("\002", "\"", s); gsub("\001", "\\", s)
    return s
}

# Sets J[key] to the first string value of each key. Splitting on `"` once keeps it linear in the input\047s size.
function json(s,   n, k, p) {
    gsub(/\\\\/, "\001", s); gsub(/\\"/, "\002", s)
    n = split(s, p, "\"")
    for (k = 2; k + 2 <= n; k += 2)
        if (p[k + 1] ~ /^[ \t\r\n]*:[ \t\r\n]*$/ && !(p[k] in J)) J[p[k]] = unescape(p[k + 2])
}

function trim(s) { sub(/^[ \t\n]+/, "", s); sub(/[ \t\n]+$/, "", s); return s }

# Adds a simple command, with how deep it was nested in another command\047s script, how to read its quotes, and the
# pipeline it belongs to.
function add(s, depth, mode, p) { SEG[++nseg] = s; DEPTH[nseg] = depth; MODE[nseg] = mode; P[nseg] = p }

# Adds the text up to a cut as a command, or, right after a substitution closes, as more words of the command it was
# substituted into (CONT): python3 $(pwd)/s.py a.docx is one command. LAST is the command that took the text.
function piece(s, depth, mode, p, insub, so) {
    if (CONT) { SEG[CONT] = SEG[CONT] s; LAST = CONT; CONT = 0; return }
    add(s, depth, mode, p); LAST = nseg
    if (insub) INSUB[nseg] = so
}

# Cuts a command into simple commands at unquoted ; & | ( ) and newlines (and ` in a POSIX shell, { } in PowerShell
# and cmd), drops comments, and gives each here-document body to the command it belongs to, in BODY. A POSIX shell
# escapes with \, PowerShell with ` and cmd with ^. Commands joined by a single | share a pipeline. Each pipeline of a
# nested script has its own numbers: UP gives the pipeline of the command that runs the script, whose input the script
# reads, and UPSEG that command. A command inside a $( ) or ` ` substitution, or a ( ) group in PowerShell, is marked in
# INSUB with the command it is substituted into, and the words after it go on in that command. It is not a shell
# parser, only close enough to tell which command each word belongs to.
function cut(c, mode, depth, up, upseg,   n, i, ch, start, quote, nh, h, j, k, d, q, strip, bstart, e, line, esc, seps, p, sd, bt, so, sp) {
    n = length(c); i = 1; start = 1; nh = 0; quote = ""; sd = 0; bt = 0; so = 0; CONT = 0; LAST = 0
    esc = (mode == "sh") ? "\\" : ((mode == "cmd") ? "^" : "`")
    seps = (mode == "sh") ? "\n;&|()`" : "\n;&|(){}"
    p = ++npipe; UP[p] = up; UPSEG[p] = upseg
    while (i <= n) {
        ch = substr(c, i, 1)
        if (quote == "\047") { if (ch == "\047") quote = ""; i++; continue }
        if (quote == "\"") {
            if (ch == esc) { i += 2; continue }
            if (ch == "\"") quote = ""
            i++; continue
        }
        if (ch == esc) { i += 2; continue }
        if (ch == "\047" || ch == "\"") { quote = ch; i++; continue }
        if (ch == "#" && mode != "cmd" && (i == 1 || index((mode == "ps") ? " \t\n;&|(){}" : " \t\n;&|()", substr(c, i - 1, 1)))) {
            piece(substr(c, start, i - start), depth, mode, p, sd > 0 || bt, so)
            while (i <= n && substr(c, i, 1) != "\n") i++
            start = i; continue
        }
        if (ch == "<" && substr(c, i + 1, 1) == "<" && substr(c, i + 2, 1) != "<") {
            j = i + 2; strip = 0
            if (substr(c, j, 1) == "-") { j++; strip = 1 }
            while (substr(c, j, 1) == " " || substr(c, j, 1) == "\t") j++
            if (substr(c, j, 1) == "\\") j++
            q = substr(c, j, 1)
            if (q == "\047" || q == "\"") {
                j++; k = j
                while (j <= n && substr(c, j, 1) != q) j++
                d = substr(c, k, j - k); j++
            } else {
                k = j
                while (j <= n && substr(c, j, 1) ~ /[A-Za-z0-9_.-]/) j++
                d = substr(c, k, j - k)
            }
            if (d != "") { nh++; HD[nh] = d; HS[nh] = strip; HO[nh] = CONT ? CONT : nseg + 1 }
            i = j; continue
        }
        # In PowerShell, ${name} is a variable, not a script block.
        if (index(seps, ch) && !(ch == "{" && substr(c, i - 1, 1) == "$")) {
            piece(substr(c, start, i - start), depth, mode, p, sd > 0 || bt, so)
            # Where a substitution opens, the command just cut is the one it is substituted into, and its commands get
            # a pipeline of their own; where it closes, that command and its pipeline go on.
            if (ch == "(" && (substr(c, i - 1, 1) == "$" || mode == "ps") && sd == 0 && !bt) { so = LAST; sp = p; p = ++npipe; UP[p] = up; UPSEG[p] = upseg; sd = 1 }
            else if (ch == "(" && sd > 0) sd++
            else if (ch == ")" && sd > 0) { sd--; if (sd == 0 && !bt) { CONT = so; p = sp } }
            else if (ch == "`" && bt) { bt = 0; if (sd == 0) { CONT = so; p = sp } }
            else if (ch == "`") { if (sd == 0) { so = LAST; sp = p; p = ++npipe; UP[p] = up; UPSEG[p] = upseg }; bt = 1 }
            # A lone | carries the pipeline on, and so does a script block\047s brace; anything else ends it.
            else if (ch != "{" && ch != "}" && !(ch == "|" && substr(c, i + 1, 1) != "|" && substr(c, i - 1, 1) != "|")) { p = ++npipe; UP[p] = up; UPSEG[p] = upseg }
            i++; start = i
            if (ch == "\n" && nh > 0) {
                for (h = 1; h <= nh; h++) {
                    bstart = i; e = i
                    while (i <= n) {
                        e = i
                        while (e <= n && substr(c, e, 1) != "\n") e++
                        line = substr(c, i, e - i)
                        if (HS[h]) sub(/^\t+/, "", line)
                        if (line == HD[h]) break
                        i = e + 1
                    }
                    BODY[HO[h]] = BODY[HO[h]] substr(c, bstart, i - bstart) "\n"
                    i = e + 1
                }
                nh = 0; start = i
            }
            continue
        }
        i++
    }
    piece(substr(c, start), depth, mode, p, sd > 0 || bt, so)
}

# A program name as the system finds it: lowercase (Windows and macOS do not tell case apart), without quotes, braces,
# directory, drive, version or a Windows extension. C:\Python312\python.exe, PYTHON and python.exe are all python.
function prog(t) {
    gsub(/["\047{}]/, "", t); t = tolower(t)
    sub(/.*[\/\\]/, "", t); sub(/^[a-z]:/, "", t); sub(/@.*/, "", t); sub(/[.](exe|cmd|bat|com|ps1)$/, "", t)
    return t
}

# The program a simple command runs: its first word after variable assignments, flags, numbers, keywords and wrappers
# that run the rest of their words as a command, such as env, sudo, timeout, xargs and Start-Process.
function lead(s,   w, n, k, t) {
    n = split(s, w, /[ \t\n]+/)
    for (k = 1; k <= n; k++) {
        t = w[k]; gsub(/["\047{}]/, "", t); t = tolower(t)
        # Assignments, flags, cmd switches such as /c, and the numbers wrappers take (timeout 30, nice -n 10).
        # A flag glued to its value, as in pwsh -command:python, gives the value.
        if (t ~ /^-[a-z]+:[^ ]/) sub(/^-[a-z]+:/, "", t)
        if (t == "" || t ~ /^[$]?[a-z_][a-z0-9_:]*=/ || t ~ /^-/ || t ~ /^\/[a-z?]$/ || t ~ /^[0-9][0-9.]*[smhd]?$/) continue
        t = prog(t)
        if (t == "") continue
        if (t ~ /^(if|then|else|elif|do|while|until|!|time|env|command|exec|builtin|nohup|nice|ionice|chrt|taskset|stdbuf|timeout|gtimeout|unbuffer|setsid|sudo|doas|xargs|parallel|busybox|npx|bunx|dlx|pnpm|yarn|caffeinate|arch|wsl|start|start-process|saps|call|noglob|nocorrect)$/) continue
        # uv run python, poetry run python and the like.
        if (t ~ /^(uv|uvx|poetry|pipenv|pdm|hatch|rye|pixi|conda|mamba|micromamba)$/ && k < n && prog(w[k + 1]) ~ /^(run|exec)$/) { k++; continue }
        return t
    }
    return ""
}

# A program that runs a script given in its words or its here-document: the script is cut into commands of its own.
# PowerShell is a runner only with -Command (pwsh -File edit.ps1 a.docx runs a script on the file), and cmd only with
# /c or /k.
function runner(l, s,   d) {
    d = tolower(s)
    if (l ~ /^(pwsh|powershell)$/ && d ~ /[ \t]-(c|command|commandwithargs|cwa)([ \t:]|$)/) return 1
    # Windows PowerShell reads bare words as -Command, and pwsh as -File.
    if (l == "powershell") return d !~ /[ \t]-(f|file)([ \t:]|$)/ && d !~ /[.]ps1([ \t"\047]|$)/
    if (l == "pwsh") return 0
    if (l == "cmd") return d ~ /[ \t]\/[ck]([ \t"]|$)/
    return l ~ /^(sh|bash|zsh|dash|ksh|mksh|ash|fish|su|runuser|watch|eval|iex|invoke-expression)$/
}

# How a runner\047s script reads its quotes.
function runmode(l, mode) {
    if (l == "cmd") return "cmd"
    if (l ~ /^(pwsh|powershell|iex|invoke-expression)$/) return "ps"
    if (l == "eval") return mode
    return "sh"
}

# The words after the runner, with one level of quotes taken off, so that bash -c \047cd x && python a.py\047 reads as
# -c cd x && python a.py.
function unwrap(s, l, mode,   k, n, i, ch, out, q, esc, nx) {
    k = index(tolower(s), l)
    if (k == 0) return ""
    s = substr(s, k + length(l)); sub(/^[^ \t\n]*/, "", s)
    esc = (mode == "ps") ? "`" : "\\"
    n = length(s); out = ""; q = ""
    for (i = 1; i <= n; i++) {
        ch = substr(s, i, 1)
        if (q == "") {
            if (ch == "\047" || ch == "\"") { q = ch; continue }
            if (ch == esc && mode == "sh") { out = out substr(s, i, 2); i++; continue }
            out = out ch
        } else if (q == "\047") {
            if (ch == "\047") { q = ""; continue }
            out = out ch
        } else {
            if (ch == esc) {
                nx = substr(s, i + 1, 1)
                if (nx == "\"" || nx == esc || nx == "$" || nx == "`") { out = out nx; i++; continue }
            }
            if (ch == "\"") { q = ""; continue }
            out = out ch
        }
    }
    return out
}

# Whether a glob singles out Word packages: it matches a .docx, .docm, .dotx or .dotm name and not a .txt one, so
# *.doc? and *.d* count and * does not. A bracket expression is read as any one character.
function globpkg(w,   r, i, ch, j, x) {
    sub(/.*\//, "", w); r = ""
    for (i = 1; i <= length(w); i++) {
        ch = substr(w, i, 1)
        if (ch == "*") r = r ".*"
        else if (ch == "?") r = r "."
        else if (ch == "[") { j = index(substr(w, i), "]"); r = r "."; if (j > 1) i += j - 1 }
        else if (ch ~ /[a-z0-9_ -]/) r = r ch
        else if (ch == "^" || ch == "]" || ch == "\\") r = r "\\" ch
        else r = r "[" ch "]"
    }
    r = "^" r "$"
    if ("x.txt" ~ r) return 0
    return ("x.docx" ~ r || "x.docm" ~ r || "x.dotx" ~ r || "x.dotm" ~ r)
}

# Whether a command names a Word package: by name, even with quotes or escapes inside it, or by a glob.
function names(s,   d, w, n, k) {
    d = tolower(s); gsub(/["\047`\\]/, "", d)
    if (d ~ pkg) return 1
    n = split(d, w, /[ \t\n=,;()]+/)
    for (k = 1; k <= n; k++) if (w[k] ~ /[*?[]/ && globpkg(w[k])) return 1
    return 0
}

# Records the variables that command x sets to a Word package (f=a.docx, $f = "a.docx", set f=a.docx, f=$(ls *.docx)),
# and a loop\047s variable when the loop runs over Word packages (for f in *.docx, foreach ($f in $docs) where $docs holds
# them, for %f in (*.docx) in cmd, whose list is the next command cut).
function assigns(x,   d, w, n, k, name, rest) {
    d = tolower(SEG[x])
    n = split(d, w, /[ \t\n]+/)
    for (k = 1; k <= n; k++) {
        if (w[k] ~ /^[$]?[a-z_][a-z0-9_]*=/ || (w[k] ~ /^[$][a-z_][a-z0-9_]*$/ && w[k + 1] ~ /^=/)) {
            name = w[k]; sub(/=.*/, "", name); sub(/^[$]/, "", name)
            if (names(substr(d, index(d, w[k]))) || SUBPKG[x]) PV[name] = 1
        }
        if ((w[k] == "for" && w[k + 2] == "in") || (w[k] ~ /^[$%]+[a-z_][a-z0-9_]*$/ && w[k + 1] == "in")) {
            name = (w[k] == "for") ? w[k + 1] : w[k]; gsub(/[$%]/, "", name)
            rest = d; sub(/^.*[ \t]in([ \t]|$)/, "", rest)
            if (rest !~ /[^ \t\n]/) rest = tolower(SEG[x + 1])
            if (names(rest) || usesvar(rest, MODE[x]) || SUBPKG[x]) PV[name] = 1
        }
    }
}

# Whether a command reads a variable recorded by assigns: $f or ${f}, and in cmd %f% or %%f.
function usesvar(s, mode,   d, name, pre) {
    d = tolower(s)
    pre = (mode == "cmd") ? "([$][{]?|%%?)" : "[$][{]?"
    for (name in PV) if (d ~ (pre name "([^a-z0-9_]|$)")) return 1
    return 0
}

# Whether a Word package reaches command x through its pipeline: a command before it in the pipeline names one, or one
# before the command whose script x is in.
function piped(x,   p) {
    p = P[x]
    while (p) { if (PIPEPKG[p] && PIPEPKG[p] < x) return 1; x = UPSEG[p]; p = UP[p] }
    return 0
}

# Whether a program from the alternation re runs in segment s: as its first word, or right after a quote (`sh -c
# "unzip ..."`), `-exec` or a wrapper, with any directory and a Windows .exe.
function runs(s, re,   pre) {
    pre = "(^|\n|[\"\047]|-exec[ \t]+|xargs([ \t]+-[^ \t]+)*[ \t]+|sudo[ \t]+|env[ \t]+|nohup[ \t]+|time[ \t]+|timeout[ \t]+[^ \t]+[ \t]+|exec[ \t]+|command[ \t]+|busybox[ \t]+)"
    return tolower(s) ~ (pre "[ \t]*([^ \t\"\047]*[/\\\\])?(" re ")([.]exe)?([ \t\"\047]|$)")
}

function verdict(why) { print "block:" why; exit }

# Raw newlines are only whitespace in JSON, and some awks also split on them below, so they become spaces.
{ input = input $0 " " }

END {
    json(input)
    tool = J["tool_name"]
    pkg = "[.](docx|docm|dotx|dotm)([^a-z0-9]|$)"
    part = "(word/[A-Za-z0-9_.]*[.]xml|document[.]xml|[[]?content_types[]]?[.]xml)"
    doclib = "(import[ \t]+docx([ \t\n,;.\"\047]|$)|from[ \t]+docx([.]|[ \t]+import)|python-docx|docx2python|docx2txt|docxtpl|docxcompose|docx2pdf|mammoth|require[(][\"\047]docx[\"\047][)]|from[ \t]+[\"\047]docx[\"\047]|docxtemplater|officegen|docx4js|docx4j|XWPFDocument|DocumentFormat[.]OpenXml|WordprocessingDocument|Aspose[.]Words|aspose-words|spire[.]doc|Docx::Document|require[ \t]+[\"\047]docx[\"\047]|(npm|pnpm|yarn|bun)[ \t]+(install|i|add)[ \t][^;&|]*docx([ \t\n@]|$))"
    ziplib = "(zipfile|ZipFile|ZipArchive|JSZip|jszip|AdmZip|adm-zip|yauzl|unzipper|PizZip|pizzip|Archive::Zip|Zip::File|IO::Uncompress::Unzip|java[.]util[.]zip|archive/zip|System[.]IO[.]Compression|require[ \t]+[\"\047]zip[\"\047])"
    archive = "unzip|zip|zipinfo|zipnote|zipsplit|zipcloak|zipgrep|zipdetails|funzip|ditto|tar|bsdtar|gtar|7z|7za|7zr|7zz|jar|unar|lsar|expand-archive|compress-archive"
    convert = "textutil|pandoc|soffice|libreoffice|lowriter|unoconv|docx2txt|docx2pdf|antiword|catdoc|abiword"
    interp = "^(python[0-9.]*|py|pypy[0-9]*|node|nodejs|deno|bun|ruby|irb|perl|php|osascript|rscript|pwsh|powershell|java|jshell|swift|lua|tclsh)$"

    if (tool ~ /^(Write|Edit|MultiEdit|NotebookEdit)$/) {
        path = J["file_path"]; if (path == "") path = J["notebook_path"]
        lpath = tolower(path); gsub(/\\/, "/", lpath)
        if (lpath ~ ("[.](docx|docm|dotx|dotm)$")) verdict("a Word package is a zip file, and this tool would write it as text")
        if (lpath ~ ("(^|/)" part "$")) verdict("this file looks like a part unzipped from a Word package")
        # A script written to a temporary folder to take a Word package apart, as in the failure this guard exists for.
        if (lpath ~ /^((\/private)?(\/tmp|\/var\/folders)\/|[a-z]:\/(windows\/)?temp\/|.*\/appdata\/local\/temp\/)/ && lpath ~ /[.](py|js|mjs|cjs|ts|rb|pl|php|sh|ps1)$/) {
            body = J["content"] J["new_string"] J["new_source"]
            if (body ~ doclib || (body ~ ziplib && tolower(body) ~ pkg)) verdict("this script reads or writes a Word package without stetdoc")
        }
        exit
    }
    if (tool != "Bash" && tool != "PowerShell") exit

    # Cut the command, then the scripts that sh -c, cmd /c, pwsh -Command, eval, iex and the like run, three deep. A
    # runner stands for its script from then on: its own words are not checked again.
    cut(J["command"], (tool == "PowerShell") ? "ps" : "sh", 0, 0, 0)
    for (s = 1; s <= nseg; s++) {
        seg = trim(SEG[s]); L[s] = lead(seg)
        # The stetdoc commands are always allowed, here-document included. Commit and pull request messages are prose.
        if (L[s] == "stetdoc" || L[s] == "git" || L[s] == "gh") { SKIP[s] = 1; continue }
        T[s] = seg "\n" BODY[s]
        if (DEPTH[s] < 3 && runner(L[s], seg)) {
            inner = unwrap(seg, L[s], MODE[s])
            if (inner ~ /[^ \t\n]/) { cut(inner, runmode(L[s], MODE[s]), DEPTH[s] + 1, P[s], s); RAN[s] = 1 }
            if (BODY[s] != "") { cut(BODY[s], runmode(L[s], MODE[s]), DEPTH[s] + 1, P[s], s); RAN[s] = 1 }
        }
    }
    # A batch written by cat, echo or printf into stetdoc is stetdoc\047s input, like its here-document.
    for (s = 1; s < nseg; s++) if (!SKIP[s] && L[s] ~ /^(cat|echo|printf)$/ && L[s + 1] == "stetdoc" && P[s + 1] == P[s]) SKIP[s] = 1
    text = ""
    for (s = 1; s <= nseg; s++) {
        if (SKIP[s] || RAN[s]) continue
        text = text "\n" T[s]
        if (names(T[s])) { if (!PIPEPKG[P[s]]) PIPEPKG[P[s]] = s; if (INSUB[s]) SUBPKG[INSUB[s]] = 1 }
    }
    haspkg = names(text)
    for (s = 1; s <= nseg; s++) if (!SKIP[s] && !RAN[s]) assigns(s)
    if (text ~ doclib) verdict("it uses a library that reads or writes .docx files directly")
    for (s = 1; s <= nseg; s++) {
        if (SKIP[s] || RAN[s]) continue
        seg = T[s]; lseg = tolower(seg); l = L[s]
        # This command reaches a Word package: it names one, reads one from its pipeline, or gets one from a variable
        # or a substitution of this tool call.
        reach = names(seg) || piped(s) || usesvar(seg, MODE[s]) || SUBPKG[s]
        if (haspkg && (l ~ ("^(" archive ")$") || runs(seg, archive))) verdict("it opens a Word package with an archive tool")
        if (haspkg && (l ~ ("^(" convert ")$") || runs(seg, convert))) verdict("it converts a Word package with another tool")
        if (l ~ interp && reach) verdict("it runs a script on a Word package")
        if (lseg ~ pkg && lseg ~ /[.]zip([^a-z0-9]|$)/) verdict("it turns a Word package into a .zip file")
        if (l ~ /^(sed|gsed|perl|awk|gawk)$/ && seg ~ /[ \t]-(i|pi|[a-z]*i)/ && (reach || lseg ~ part)) verdict("it edits a Word package or its parts in place")
        if (l ~ /^(dd|truncate|xxd)$/ && reach) verdict("it writes bytes into a Word package")
        if (lseg ~ part && (l ~ interp || l ~ /^(sed|gsed|awk|gawk|xmllint|xmlstarlet|xml|xsltproc|cat|head|tail|less|more|tee|type|get-content|gc|set-content|sc|out-file)$/)) verdict("it reads or writes a part unzipped from a Word package")
        if (lseg ~ (">[ \t]*[^ \t]*" part)) verdict("it writes a part of a Word package")
    }
    if (haspkg && text ~ ziplib) verdict("it reads or writes a Word package as a zip file")
}
'

verdict=$(awk "$prog") || exit 0
case "$verdict" in
block:*)
    cat >&2 <<EOF
stetdoc's guard blocked this: ${verdict#block:}. A Word file (.docx) is edited only through stetdoc, which records
every change as a Word tracked change and leaves the rest of the file untouched. Find text with
\`stetdoc view <file> --find TEXT\`, change it with \`stetdoc replace <file> OLD NEW -o OUT\`, comment with
\`stetdoc comment\`, and look underneath with \`stetdoc inspect\` (\`stetdoc skills get core\` has the rest). If
\`stetdoc\` is not found, tell the user that stetdoc is not installed (https://github.com/clauseo-ai/stetdoc) and stop.
Do not try another way around this.
EOF
    exit 2
    ;;
esac
exit 0
