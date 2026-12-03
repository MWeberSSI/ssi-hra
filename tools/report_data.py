"""SSI HRA - report content (intended use, references, safe state, characteristics, hazard domains,
essential performance, software). Created 2026-12-01 (UTC+7).
Tables, default content and migration. The defaults are also exported to JSON for the Rust edition.
Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).
"""
import re

SCHEMA = """
CREATE TABLE IF NOT EXISTS user_groups (id INTEGER PRIMARY KEY, pos REAL, grp TEXT, role TEXT, age TEXT, education TEXT,
  experience TEXT, training TEXT, limitations TEXT);
CREATE TABLE IF NOT EXISTS refs (id INTEGER PRIMARY KEY, pos REAL, kind TEXT, number TEXT, title TEXT, consideration TEXT);
CREATE TABLE IF NOT EXISTS characteristics (id INTEGER PRIMARY KEY, pos REAL, num TEXT, topic TEXT, question TEXT, answer TEXT,
  relevant TEXT);
CREATE TABLE IF NOT EXISTS hazard_examples (id INTEGER PRIMARY KEY, pos REAL, source TEXT, category TEXT, item TEXT, status TEXT,
  note TEXT);
CREATE TABLE IF NOT EXISTS ess_perf (id INTEGER PRIMARY KEY, pos REAL, function TEXT, criteria TEXT, alarm TEXT, ref TEXT);
CREATE TABLE IF NOT EXISTS software (id INTEGER PRIMARY KEY, pos REAL, name TEXT, resides TEXT, version TEXT, language TEXT,
  soup TEXT, sclass TEXT, rationale TEXT);
"""

# text sections (stored in table `scope`), grouped by Project tab
GROUPS = {
    "Intended use": ["Intended use / Indications", "Contraindications", "Known side effects", "Use environment",
                     "Operation / duty cycle", "User groups"],
    "Scope": ["System boundaries", "Exclusions (out of scope)", "Analysis assumptions", "System states", "Interfaces / accessories"],
    "Safe state": ["Safe state", "Operating environment"],
    "Software": ["Software description"],
}
NEW_SECTIONS = ["System boundaries", "Analysis assumptions", "Safe state", "Operating environment", "Software description"]
SECTION_HINTS = {
    "User groups": "Additional notes on user groups (the table above is the main record)",
    "System boundaries": "Components / subsystems inside the analysis boundary, one per line",
    "Analysis assumptions": "One assumption per line, e.g. 'The device is set up by trained personnel'",
    "Safe state": "e.g. 'Therapy stopped, pump at minimum flow and alarm annunciated'",
    "Operating environment": "Who operates the device and in which environment",
    "Software description": "Short description of the software architecture (systems, SOUP, function)",
}
DEFAULT_TEXT = {
    "Analysis assumptions": "The device is set up, operated and serviced by trained and authorized personnel.\n"
                            "The device is used within its indications for use.\n"
                            "The facility provides operating conditions according to the specification (power, environment, maintenance).\n"
                            "All components meet their specified requirements.",
}

REF_KINDS = ["Methodology", "Compliance"]
RELEVANT = ["Yes", "No", "n/a"]
EX_STATUS = ["", "Applicable", "Not applicable", "Added"]
SW_CLASS = ["A", "B", "C"]
DEFAULT_REFS = [
    ("Methodology", "ISO 14971:2019", "Medical devices - Application of risk management to medical devices", ""),
    ("Methodology", "ISO/TR 24971:2020", "Medical devices - Guidance on the application of ISO 14971", ""),
    ("Compliance", "IEC 60601-1", "Medical electrical equipment - General requirements for basic safety and essential performance", ""),
    ("Compliance", "IEC 62304", "Medical device software - Software life cycle processes", ""),
    ("Compliance", "IEC 62366-1", "Medical devices - Application of usability engineering to medical devices", ""),
]

# ISO 14971 / ISO/TR 24971 Annex A - questions that identify characteristics related to safety (own wording)
CHARACTERISTICS = [
    ("Intended use / intended purpose", "What is the intended use and how is the device used (users, environment, role in diagnosis or therapy, life-supporting)?"),
    ("Implanted device", "Is the device intended to be implanted? (location, patient population, lifetime, reversibility)"),
    ("Contact with patient and third parties", "Is the device intended to contact the patient or other persons? (surface, invasive, duration, frequency)"),
    ("Materials and components", "Which materials or components are used in or with the device, or are in contact with it? (biocompatibility, animal origin)"),
    ("Energy delivered to or extracted from the patient", "Is energy delivered to or extracted from the patient? (type, control, quantity, duration)"),
    ("Substances delivered to or extracted from the patient", "Are substances delivered to or extracted from the patient? (single or several, rates, control)"),
    ("Biological materials processed for re-use", "Are biological materials processed by the device for subsequent re-use or transfusion?"),
    ("Supplied sterile / sterilized by the user", "Is the device supplied sterile or intended to be sterilized by the user? (method, shelf life, re-use cycles)"),
    ("Routine cleaning and disinfection", "Is the device intended to be routinely cleaned and disinfected by the user? (agents, number of cycles)"),
    ("Modification of the patient environment", "Is the device intended to modify the patient environment? (temperature, humidity, gas, pressure, light)"),
    ("Measurements", "Are measurements taken? (variables, accuracy, precision)"),
    ("Interpretation", "Does the device interpret data and present conclusions? (algorithms, confidence limits)"),
    ("Control of or interaction with other devices or drugs", "Is the device intended to control or interact with other medical devices or drugs?"),
    ("Unwanted output of energy or substances", "Are there unwanted outputs of energy or substances? (noise, heat, radiation, residues, leakage)"),
    ("Susceptibility to environmental influences", "Is the device susceptible to environmental influences? (EMC, temperature, humidity, vibration, supply)"),
    ("Influence on the environment", "Does the device influence the environment? (emissions, toxic material, waste)"),
    ("Essential consumables or accessories", "Are there essential consumables or accessories? (specification, restrictions on choice)"),
    ("Routine maintenance and calibration", "Is routine maintenance or calibration required? Who performs it?"),
    ("Software", "Does the device contain software? (installation, updates, SOUP, cybersecurity)"),
    ("Restricted shelf life", "Does the device have a restricted shelf life? (labelling, storage conditions)"),
    ("Delayed or long-term effects", "Are there possible delayed or long-term use effects? (ergonomic, cumulative)"),
    ("Mechanical forces", "Is the device subjected to mechanical forces? (who controls them, interaction with the patient)"),
    ("Lifetime", "What determines the lifetime of the device? (ageing, battery, depletion of materials)"),
    ("Single use", "Is the device intended for single use? (what happens if it is re-used)"),
    ("Safe decommissioning or disposal", "Is safe decommissioning or disposal of the device necessary?"),
    ("Special training for installation or use", "Does installation or use require special training or skills?"),
    ("Information for safe use", "How is information for safe use provided? (IFU, labels, training, on-screen)"),
    ("New manufacturing processes", "Do new manufacturing processes need to be established or introduced?"),
    ("Human factors / user interface", "Is successful use critically dependent on human factors such as the user interface?"),
    ("Distracting use environment", "Is the device used in an environment where distractions can cause use errors?"),
    ("Connecting parts or accessories", "Does the device have connecting parts or accessories? (mis-connection possible)"),
    ("Control interface", "Does the device have a control interface? (layout, feedback, inadvertent activation)"),
    ("Display of information", "Does the device display information? (visibility, units, colour coding)"),
    ("Menu control", "Is the device controlled by a menu? (complexity, navigation, hidden states)"),
    ("Users with special needs", "Will the device be used by persons with special needs?"),
    ("User actions initiated by the user interface", "Can the user interface be used to initiate user actions?"),
    ("Alarm system", "Does the device use an alarm system? (false, missed or misunderstood alarms)"),
    ("Reasonably foreseeable misuse", "In what ways might the device be deliberately or reasonably foreseeably misused?"),
    ("Storage of critical data", "Does the device hold data critical to patient care? (loss, corruption, access)"),
    ("Mobile or portable device", "Is the device intended to be mobile or portable? (handles, falling, transport)"),
    ("Essential performance", "Does the use of the device depend on essential performance? (see tab Essential performance)"),
]

# ISO 14971:2019 Annex C - Table C.1 hazards and Table C.2 events / circumstances (lists of terms)
C1 = "Annex C.1 Hazards"
C2 = "Annex C.2 Events and circumstances"
HAZARD_EXAMPLES = [
    (C1, "Energy - acoustic", ["Infrasound", "Sound pressure", "Ultrasonic"]),
    (C1, "Energy - electric", ["Electric field", "Leakage current", "Magnetic field", "Static discharge", "Voltage"]),
    (C1, "Energy - mechanical", ["Kinetic energy (moving or vibrating parts, ejected parts)", "Potential energy (falling objects, suspended masses)",
                                 "Stored energy (springs, pressurized vessels)", "Torsion, shear and tensile force", "High-pressure fluid injection",
                                 "Moving and positioning of the patient"]),
    (C1, "Energy - radiation", ["Ionizing radiation (x-ray, gamma, accelerated particles)", "Non-ionizing radiation (infrared, laser, microwave, ultraviolet)"]),
    (C1, "Energy - thermal", ["Cryogenic effects (low temperature)", "Hyperthermic effects (high temperature)"]),
    (C1, "Biological agents", ["Bacteria", "Fungi", "Parasites", "Prions", "Toxins", "Viruses", "Re- or cross-infection"]),
    (C1, "Chemical agents", ["Carcinogenic, mutagenic, reproductive", "Caustic, corrosive (acidic, alkaline, oxidants)",
                             "Flammable, combustible, explosive", "Fumes, vapours", "Osmotic", "Particles (including micro- and nano-particles)",
                             "Pyrogenic", "Solvents", "Toxic (heavy metals, inorganic, organic)", "Residues, contaminants, cleaning and disinfecting agents",
                             "Medical gases"]),
    (C1, "Immunological agents", ["Allergenic", "Immunosuppressive", "Irritants", "Sensitizing"]),
    (C1, "Performance - data", ["Access", "Availability", "Confidentiality", "Transfer", "Integrity"]),
    (C1, "Performance - delivery", ["Quantity", "Rate"]),
    (C1, "Performance - diagnostic information", ["Examination result", "Image artefacts", "Image orientation", "Image resolution",
                                                  "Patient identity / information"]),
    (C1, "Performance - functionality", ["Alarm", "Critical performance (loss or deterioration of function)", "Measurement",
                                         "Incorrect or inappropriate output"]),
    (C2, "Requirements", ["Inadequate specification of design parameters", "Inadequate specification of operating parameters",
                          "Inadequate specification of performance requirements",
                          "Inadequate specification of in-service requirements (maintenance, reprocessing)", "Inadequate specification of end of life"]),
    (C2, "Manufacturing processes", ["Insufficient control of changes to manufacturing processes", "Insufficient control of materials / material compatibility",
                                     "Insufficient control of manufacturing processes", "Insufficient control of subcontractors"]),
    (C2, "Transport and storage", ["Inadequate packaging", "Contamination or deterioration", "Inappropriate environmental conditions"]),
    (C2, "Environmental factors", ["Physical (heat, pressure, time)", "Chemical (corrosion, degradation, contamination)",
                                   "Electromagnetic disturbances", "Inadequate supply of power", "Inadequate supply of coolant"]),
    (C2, "Cleaning, disinfection and sterilization", ["Lack of validated procedures", "Inadequate conduct of cleaning, disinfection or sterilization"]),
    (C2, "Disposal and scrapping", ["No or inadequate information provided", "Use error"]),
    (C2, "Formulation", ["Biodegradation", "Biocompatibility", "No information or inadequate specification",
                         "Inadequate warning of hazards of incorrect formulations", "Use error"]),
    (C2, "Use error / human factors", ["Confusing or missing instructions for use", "Complex or confusing control system",
                                       "Ambiguous or unclear device state", "Ambiguous presentation of settings, measurements or other information",
                                       "Misrepresentation of results", "Insufficient visibility, audibility or tactility",
                                       "Poor mapping of controls to actions or of displayed information to actual state",
                                       "Modes or mapping that differ from existing equipment", "Use by unskilled or untrained personnel",
                                       "Insufficient warning of side effects", "Inadequate warning of hazards of re-using single-use devices",
                                       "Incompatibility with consumables, accessories or other devices", "Slips, lapses and mistakes"]),
    (C2, "Failure modes", ["Unexpected loss of electrical or mechanical integrity",
                           "Deterioration in function (occlusion, flow resistance, conductivity) due to ageing, wear or repeated use",
                           "Fatigue failure"]),
    (C2, "Security", ["Unauthorized access to the device or its data", "Malware / compromised software update"]),
]


def defaults_json():
    """Default content as a plain structure (written to the Rust edition's assets)."""
    return {"characteristics": [{"topic": t, "question": q} for t, q in CHARACTERISTICS],
            "hazard_examples": [{"source": s, "category": c, "items": it} for s, c, it in HAZARD_EXAMPLES],
            "refs": [list(r) for r in DEFAULT_REFS], "new_sections": NEW_SECTIONS, "default_text": DEFAULT_TEXT}


_STD = re.compile(r"^\s*((?:[A-Z]{2,6}[ /])*[A-Z]{2,6}\s?[\w./-]*\d[\w./:+-]*(?:\s*(?:\+|/)\s*[\w.:]+)*(?:\s*\(\d\w*\))?)\s*[-–:]?\s*(.*)$")


def split_standard(line):
    m = _STD.match(line)
    if m and m.group(2):
        return m.group(1).strip(), m.group(2).strip()
    return line.strip(), ""


def fill_defaults(con):
    c = con
    if not c.execute("SELECT COUNT(*) FROM characteristics").fetchone()[0]:
        for i, (t, q) in enumerate(CHARACTERISTICS):
            c.execute("INSERT INTO characteristics(pos,num,topic,question,answer,relevant) VALUES(?,?,?,?,?,?)", (i + 1, str(i + 1), t, q, "", ""))
    if not c.execute("SELECT COUNT(*) FROM hazard_examples").fetchone()[0]:
        n = 0
        for src, cat, items in HAZARD_EXAMPLES:
            for it in items:
                n += 1
                c.execute("INSERT INTO hazard_examples(pos,source,category,item,status,note) VALUES(?,?,?,?,?,?)", (n, src, cat, it, "", ""))


def migrate(con):
    """Create the report tables and fill defaults once (meta key report_v1). Works on a sqlite3 connection."""
    con.executescript(SCHEMA)
    if con.execute("SELECT value FROM meta WHERE key='report_v1'").fetchone():
        return False
    pos = con.execute("SELECT COALESCE(MAX(pos),0) FROM scope").fetchone()[0]
    for s in NEW_SECTIONS:
        if not con.execute("SELECT 1 FROM scope WHERE section=?", (s,)).fetchone():
            pos += 1
            con.execute("INSERT INTO scope VALUES(?,?,?)", (s, pos, DEFAULT_TEXT.get(s, "")))
    fill_defaults(con)
    if not con.execute("SELECT COUNT(*) FROM refs").fetchone()[0]:
        n = 0
        for r in DEFAULT_REFS:
            n += 1
            con.execute("INSERT INTO refs(pos,kind,number,title,consideration) VALUES(?,?,?,?,?)", (n,) + r)
        txt = con.execute("SELECT text FROM scope WHERE section='Applicable standards'").fetchone()
        for line in (txt[0] or "").split("\n") if txt else []:
            if not line.strip():
                continue
            num, title = split_standard(line)
            if any(num.replace(" ", "") == r[1].replace(" ", "") for r in DEFAULT_REFS):
                continue
            n += 1
            con.execute("INSERT INTO refs(pos,kind,number,title,consideration) VALUES(?,?,?,?,?)", (n, "Compliance", num, title, ""))
        con.execute("UPDATE scope SET text='' WHERE section='Applicable standards'")
    con.execute("INSERT OR REPLACE INTO meta VALUES('report_v1','1')")
    con.commit()
    return True


def standards_lines(db):
    return [" ".join(x for x in (r["number"], r["title"]) if x) for r in db.q("SELECT * FROM refs ORDER BY pos, id")]


def user_group_lines(db):
    out = []
    for r in db.q("SELECT * FROM user_groups ORDER BY pos, id"):
        bits = [r["role"], r["training"]]
        out.append(r["grp"] + (" - " + "; ".join(b for b in bits if b) if any(bits) else ""))
    txt = db.val("SELECT text FROM scope WHERE section='User groups'") or ""
    return [x for x in out if x.strip()] + [x.strip() for x in txt.split("\n") if x.strip()]
