"""Generate reproducible CSVs with uniform and skewed doctor keys."""

import argparse
import csv
from pathlib import Path
from random import Random

DOCTORS = 1_000
CARDIOLOGISTS = 10
PATIENTS = 20_000
APPOINTMENTS = 100_000
CLINICS = 200
CLINICS_PER_REGION = 10


def write_csv(directory, name, header, rows):
    with (directory / f"{name}.csv").open("w", encoding="utf-8", newline="") as file:
        writer = csv.writer(file)
        writer.writerow(header)
        writer.writerows(rows)


def generate(directory, seed, cardiology_appointments, include_clinics):
    directory.mkdir(parents=True)
    rng = Random(seed)
    doctors = [
        1 + index % CARDIOLOGISTS for index in range(cardiology_appointments)
    ] + [
        1 + CARDIOLOGISTS + index % (DOCTORS - CARDIOLOGISTS)
        for index in range(APPOINTMENTS - cardiology_appointments)
    ]
    rng.shuffle(doctors)
    header = ["id", "patient_id", "doctor_id"]
    appointments = (
        (index, rng.randint(1, PATIENTS), doctor)
        for index, doctor in enumerate(doctors, 1)
    )
    if include_clinics:
        header.append("clinic_id")
        clinic_ids = [1 + index % CLINICS for index in range(APPOINTMENTS)]
        Random(seed + 1).shuffle(clinic_ids)
        appointments = (appointment + (clinic,) for appointment, clinic in
                        zip(appointments, clinic_ids))
        write_csv(
            directory, "clinics", ["id", "region"],
            ((index, "North" if index <= CLINICS_PER_REGION
              else f"Region {(index - 1) // CLINICS_PER_REGION:02}")
             for index in range(1, CLINICS + 1)),
        )
    write_csv(directory, "appointments", header, appointments)
    write_csv(
        directory, "patients", ["id", "name"],
        ((index, f"Patient {index}") for index in range(1, PATIENTS + 1)),
    )
    write_csv(
        directory, "doctors", ["id", "specialty"],
        ((index, "Cardiology" if index <= CARDIOLOGISTS
          else f"Specialty {(index - 1) // CARDIOLOGISTS:02}")
         for index in range(1, DOCTORS + 1)),
    )
    fixture = "benchmark" if include_clinics else "demo"
    catalog = Path(__file__).resolve().parent.parent / "fixtures" / fixture / "catalog.tsv"
    (directory / "catalog.tsv").write_bytes(catalog.read_bytes())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new output directory")
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--clinics", action="store_true", help="add clinics and an appointment clinic key")
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    generate(args.output / "uniform", args.seed, 1_000, args.clinics)
    generate(args.output / "skewed", args.seed, 40_000, args.clinics)


if __name__ == "__main__":
    main()
