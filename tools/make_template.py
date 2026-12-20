"""Dev-time helper: builds the AAF definitions template embedded in the Rust crate.

Uses pyaaf2 (MIT) to produce an AAF file with an empty ContentStorage but a
Dictionary/MetaDictionary holding every definition the converter refers to.
`dump_template.py` then serialises it into crates/timelines/assets/template.bin.
Run:  python3 tools/make_template.py /tmp/template.aaf
"""
import sys
import aaf2

out = sys.argv[1]
with aaf2.open(out, 'w') as f:
    d = f.dictionary
    sound = d.lookup_datadef('sound')
    legacy_sound = d.lookup_datadef('DataDef_LegacySound')

    for auid, name, desc_cls in (
        ("4b1c1a45-03f2-11d4-80fb-006008143e6f", "AIFC Codec", "AIFCDescriptor"),
        ("820f09b1-eb9b-11d2-809f-006008143e6f", "WAVE Codec", "WAVEDescriptor"),
    ):
        c = f.create.CodecDef(d, auid, name, "", desc_cls, ("DataDef_Sound", "DataDef_LegacySound"))
        d.register_def(c)

    amp = f.create.ParameterDef("e4962321-2267-11d3-8a4c-0050040ef7d2", "Amplitude multiplier", "Amplitude multiplier", "Rational")
    d.register_def(amp)
    amp['DisplayUnits'].value = " "
    level = f.create.ParameterDef("e4962320-2267-11d3-8a4c-0050040ef7d2", "Level", "Level", "Rational")
    d.register_def(level)
    level['DisplayUnits'].value = " "

    gain = f.create.OperationDef("9d2ea894-0968-11d3-8a38-0050040ef7d2", "Mono Audio Gain", "")
    d.register_def(gain)
    gain.media_kind = 'sound'
    gain['IsTimeWarp'].value = False
    gain['Bypass'].value = 0
    gain['NumberInputs'].value = 1
    gain.parameters.append(amp)

    diss = f.create.OperationDef("0c3bea41-fc05-11d2-8a29-0050040ef7d2", "Mono Audio Dissolve", "")
    d.register_def(diss)
    diss.media_kind = 'sound'
    diss['IsTimeWarp'].value = False
    diss['Bypass'].value = 0
    diss['NumberInputs'].value = 2
    diss.parameters.append(level)

    for auid, name, desc in (
        ("5b6c85a4-0ede-11d3-80a9-006008143e6f", "LinearInterp", "Linear keyframe interpolation"),
        ("5b6c85a5-0ede-11d3-80a9-006008143e6f", "ConstantInterp", "Constant keyframe interpolation"),
        ("15829ec3-1f24-458a-960d-c65bb23c2aa1", "LogInterp", "Logarithmic keyframe interpolation"),
        ("c09153f7-bd18-4e5a-ad09-cbdd654fa001", "PowerInterp", "Power keyframe interpolation"),
    ):
        d.register_def(f.create.InterpolationDef(auid, name, desc))
print("wrote", out)
