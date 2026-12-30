import re, collections, json
base = "/home/proart/projects/tripartite-lfm/.research-cache/gln-crates/"
src = open(base + "flash-scratch/Challenge.lean", encoding="utf-8").read()
lines = src.split("\n")
out = {}

# ---- keyword counts (line-anchored with modifiers) ----
def c(rx): return len(re.findall(rx, src, flags=re.M))
kw = {
 "def": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*def\s"),
 "abbrev": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*abbrev\s"),
 "structure": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*structure\s"),
 "inductive": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*inductive\s"),
 "class": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*class\s"),
 "theorem": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*theorem\s"),
 "lemma": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*lemma\s"),
 "instance": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*instance\s"),
 "opaque": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*opaque\s"),
 "axiom": c(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*axiom\s"),
}
out["keyword_counts"] = kw
out["keyword_total"] = sum(kw.values())

# ---- records ----
decl_re = re.compile(r"^(?:noncomputable\s+|private\s+|protected\s+|partial\s+)*(def|abbrev|structure|inductive|class|theorem|lemma|instance|opaque|axiom)\s+([^\s({\[:]+)")
frames = []
records = []
for i, l in enumerate(lines, 1):
    m = re.match(r"^namespace\s+(\S+)", l)
    if m: frames.append(("ns", m.group(1))); continue
    m = re.match(r"^section\s*(\S+)?\s*$", l)
    if m: frames.append(("sec", m.group(1))); continue
    m = re.match(r"^end\s*(\S+)?\s*$", l)
    if m:
        nm = m.group(1)
        if nm is None:
            if frames: frames.pop()
        else:
            for j in range(len(frames)-1, -1, -1):
                if frames[j][1] == nm: del frames[j:]; break
        continue
    m = decl_re.match(l)
    if m:
        records.append({"line": i, "kind": m.group(1), "short": m.group(2),
                        "fq": ".".join([f[1] for f in frames if f[0] == "ns"] + [m.group(2)])})
records.sort(key=lambda r: r["line"])
out["n_records"] = len(records)
out["n_anonymous_instances"] = kw["instance"] - sum(1 for r in records if r["kind"]=="instance")

# ---- short-name / fq dup ----
short = collections.Counter(r["short"] for r in records)
fq = collections.Counter(r["fq"] for r in records)
out["n_short_dup"] = sum(1 for k,v in short.items() if v > 1)
out["n_fq_dup"] = sum(1 for k,v in fq.items() if v > 1)
out["grandriemann_lines"] = [r["line"] for r in records if r["short"]=="GrandRiemann"]
out["words_lines"] = [r["line"] for r in records if r["short"]=="Words"]
out["ramanujan_lines"] = [r["line"] for r in records if r["short"]=="Ramanujan"]

# ---- bodies ----
bodies = {}
for idx, r in enumerate(records):
    start = r["line"] - 1
    end = records[idx+1]["line"] - 1 if idx+1 < len(records) else len(lines)
    bodies[r["fq"]] = "\n".join(lines[start:end])

# ---- prop-valued (loose) ----
def loose_prop(body):
    t = body.split(":=")[0]
    return bool(re.search(r":\s*Prop\b", t))
prop_by_kind = collections.Counter()
for r in records:
    if loose_prop(bodies[r["fq"]]):
        prop_by_kind[r["kind"]] += 1
out["prop_valued_by_kind"] = dict(prop_by_kind)
out["prop_total"] = sum(prop_by_kind.values())
# single-line def...:Prop subset
out["single_line_def_prop"] = len(re.findall(r"^\s*(?:noncomputable\s+)?(?:irreducible\s+)?(?:private\s+)?def\s+\S+[^\n]*?:\s*Prop\b", src, re.M))

# ---- Results theorems + clauses + atoms ----
res_idx = [i for i,r in enumerate(records) if r["kind"]=="theorem" and r["fq"].startswith("Results.")]
out["n_results_theorems"] = len(res_idx)
def stmt_of(i):
    start = records[i]["line"] - 1
    end = records[i+1]["line"] - 1 if i+1 < len(records) else len(lines)
    chunk = "\n".join(lines[start:end])
    depth = 0
    for k, ch in enumerate(chunk):
        if ch in "([{": depth += 1
        elif ch in ")]}": depth -= 1
        elif depth == 0 and chunk[k:k+2] == ":=": return chunk[:k]
    return chunk
def count_and(s, toplevel=True):
    depth = 0; n = 0
    for ch in s:
        if ch in "([{": depth += 1
        elif ch in ")]}": depth -= 1
        elif ch == "\u2227" and (depth == 0 or not toplevel): n += 1
    return n
tok = re.compile(r"[A-Za-z_][A-Za-z0-9_']*(?:\.[A-Za-z0-9_']+)+")
rows = []
union = set()
summed = 0
for i in res_idx:
    s = stmt_of(i)
    atoms = set(tok.findall(s))
    union |= atoms
    summed += len(atoms)
    rows.append({"fq": records[i]["fq"], "top_and": count_and(s, True), "all_and": count_and(s, False),
                 "clauses": count_and(s, True)+1, "atoms": len(atoms)})
out["sum_top_and"] = sum(x["top_and"] for x in rows)
out["sum_all_and"] = sum(x["all_and"] for x in rows)
out["sum_clauses"] = sum(x["clauses"] for x in rows)
out["clause_min"] = min(x["clauses"] for x in rows)
out["clause_max"] = max(x["clauses"] for x in rows)
out["union_atoms"] = len(union)
out["summed_atoms"] = summed
# type_of aliases
out["type_of_aliases"] = [r["fq"].split(".")[-1] for i in res_idx if "type_of%" in stmt_of(i)]

# ---- sorry / new_file / vacuity ----
out["sorry"] = len(re.findall(r"\bsorry\b", src))
out["sorry_trailing"] = len([l for l in lines if re.search(r":=\s*sorry\s*$", l)])
odd = [(i+1, l.strip()[:80]) for i,l in enumerate(lines) if re.search(r"\bsorry\b", l) and not re.search(r":=\s*sorry\s*$", l)]
out["sorry_nontrailing"] = odd
out["new_file"] = len(re.findall(r"\bnew_file\b", src))
out["vacuity_prop_true"] = len(re.findall(r":\s*Prop\s*:=\s*True\b", src))
out["vacuity_true_and"] = len(re.findall(r"True\s*\u2227", src))

json.dump(out, open(base + "stage3/claim-surface/scripts/probe3-out.json", "w"), indent=1)
for k in ["keyword_counts","keyword_total","n_records","n_anonymous_instances","n_short_dup","n_fq_dup",
          "grandriemann_lines","words_lines","ramanujan_lines","prop_valued_by_kind","prop_total",
          "single_line_def_prop","n_results_theorems","sum_top_and","sum_all_and","sum_clauses",
          "clause_min","clause_max","union_atoms","summed_atoms","type_of_aliases","sorry","sorry_trailing",
          "sorry_nontrailing","new_file","vacuity_prop_true","vacuity_true_and"]:
    print(k, "=", json.dumps(out.get(k), ensure_ascii=False))
