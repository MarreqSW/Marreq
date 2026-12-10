-- Expand the allowed report types while keeping the legacy values valid.
ALTER TABLE report_templates
    DROP CONSTRAINT report_templates_report_type_check,
    ADD CONSTRAINT report_templates_report_type_check
        CHECK (report_type IN ('vcd', 'coverage', 'specification'));
