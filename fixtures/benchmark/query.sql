SELECT p.name
FROM appointments AS a
JOIN patients AS p ON a.patient_id = p.id
JOIN doctors AS d ON a.doctor_id = d.id
JOIN clinics AS c ON a.clinic_id = c.id
WHERE d.specialty = 'Cardiology' AND c.region = 'North';
