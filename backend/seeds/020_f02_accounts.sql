-- F02 accounts: organizer A, organizer B and the participant, with the
-- credentials documented in README.md (password: catraca123). Each hash is a
-- precomputed argon2id PHC string with its own salt. A re-run restores name,
-- role and password, and never changes an id.
INSERT INTO users (id, name, email, role, password_hash) VALUES
    ('0f020000-0000-4000-8000-00000000000a', 'Organizador A', 'organizador.a@catraca.dev', 'organizer',
     '$argon2id$v=19$m=19456,t=2,p=1$kgNqlDwjefwiMl7vQVFZZg$8jZREGaJp1H/y5NfGHavO82G+u2aRfU8O5WAFBvZng4'),
    ('0f020000-0000-4000-8000-00000000000b', 'Organizador B', 'organizador.b@catraca.dev', 'organizer',
     '$argon2id$v=19$m=19456,t=2,p=1$efNfqMnxqQLnC3xsX2SFEA$wR7TRlzCZ0iKOcS8/A2lm3zRlGtNKp5+YE79mp3VIcw'),
    ('0f020000-0000-4000-8000-00000000000c', 'Participante', 'participante@catraca.dev', 'participant',
     '$argon2id$v=19$m=19456,t=2,p=1$1L3Xy/a97PiZQyv9rrn1vQ$BGOSN4ye6IyjDWO9l3K+LXXklzQK68tTqhAHzCJMe+U')
ON CONFLICT (email) DO UPDATE
    SET name = EXCLUDED.name,
        role = EXCLUDED.role,
        password_hash = EXCLUDED.password_hash;
