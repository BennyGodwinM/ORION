# Atmosphere models (PHY-15, MIL-10)

The flow-condition calculator names its atmosphere model and offers five:

| Model | Source | Range |
|---|---|---|
| Standard | 1976 US Standard Atmosphere | per `atmosphere.rs` |
| Hot | MIL-HDBK-310 (1997) 5.3.1.1.2, 1-percent high temperature | 0 to 80 km |
| Cold | MIL-HDBK-310 (1997) 5.3.1.2.2, 1-percent low temperature | 0 to 80 km |
| Tropical | AFGL model 1, tropical, 15 N annual mean (substitute) | 0 to 50 km |
| Polar | AFGL model 5, subarctic winter, 60 N January (substitute) | 0 to 50 km |

## For review: the tropical and polar atmospheres are substitutes

MIL-10 asks for the tropical and polar atmospheres of MIL-HDBK-310. The handbook tabulates only
the hot and cold 1-percent days at altitude; it has no tropical or polar profile of that form.
Until Benny names another source, the two are taken from the AFGL reference atmospheres, a
US Air Force publication released to the public:

- Anderson, G. P., Clough, S. A., Kneizys, F. X., Chetwynd, J. H., Shettle, E. P. (1986),
  *AFGL Atmospheric Constituent Profiles (0-120 km)*, AFGL-TR-86-0110, DTIC ADA175173.
- Based on McClatchey, R. A. et al. (1972), *Optical Properties of the Atmosphere (third
  edition)*, AFCRL-72-0497.

The temperatures were read from the RFM distribution of the tables (`tro.atm`, `saw.atm`,
eodg.atm.ox.ac.uk/RFM/atm) and agree with the report. Polar uses the subarctic winter model, the
coldest of the six, because the AFGL set has no arctic profile; the 1966 US Standard Atmosphere
Supplements have one (75 N), which is not in a source the container could read. Pressure is
integrated hydrostatically from 101 325 Pa, as for the hot and cold days; it agrees with the AFGL
pressure column within 1.5 percent up to 30 km (tested).

To use the handbook's (or MIL-STD-210's) own values instead, replace `TROPICAL_AFGL` and
`POLAR_AFGL` in `crates/case-writer/src/atmosphere_310.rs`; the model names show the source.
