    use super::*;
    use counts_core::PaymentMode;
    use rust_decimal::Decimal;
    use uuid::Uuid;

    #[test]
    fn generates_valid_pdf_header_and_eof() {
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Shree Ganesh Traders".into(),
            legal_name: None,
            mandi_name: Some("APMC Yard".into()),
            address: Some("Shop 14".into()),
            city: Some("Nashik".into()),
            state: None,
            phone: Some("9820000000".into()),
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let v = Voucher {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            voucher_no: 7,
            voucher_prefix: "PM".into(),
            voucher_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            voucher_type: VoucherType::Payment,
            payment_mode: PaymentMode::BankTransfer,
            party_id: None,
            party_name_snap: Some("Ramesh Patil".into()),
            amount: Decimal::from(31200),
            reference_no: Some("NEFT123".into()),
            narration: "Farmer commission payout".into(),
            notes: String::new(),
            status: VoucherStatus::Posted,
            void_reason: None,
            created_by: "Owner".into(),
            workstation: Some("counter-1".into()),
            created_at: chrono::Utc::now(),
            entries: Vec::new(),
        };

        let a5 = render_voucher_pdf(&firm, &v, PageSize::A5);
        assert!(a5.starts_with(b"%PDF-1.4"));
        assert!(a5.ends_with(b"%%EOF\n"));

        let summary = CashbookSummary {
            opening_balance: Decimal::from(100000),
            total_payments: Decimal::from(31200),
            closing_balance: Decimal::from(68800),
            posted_count: 1,
            ..Default::default()
        };
        let a4 = render_daybook_pdf(&firm, v.voucher_date, &summary, &[v], PageSize::A4);
        assert!(a4.starts_with(b"%PDF-1.4"));
        assert!(a4.ends_with(b"%%EOF\n"));
    }

    #[test]
    fn renders_party_statement_pdf() {
        use counts_core::{
            BalanceSide, Party, PartyType, RawPartyEntry, TradeCharge, TradeLedgerDetail,
            TradeLine, build_party_statement,
        };
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Sample Mandi Firm".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let party = Party {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            code: None,
            name: "Fresh Mart".into(),
            party_type: PartyType::Buyer,
            village_or_city: Some("Pune".into()),
            phone: Some("98220 22202".into()),
            gstin: None,
            opening_balance: Decimal::from(50000),
            opening_side: BalanceSide::Dr,
            credit_limit: Some(Decimal::from(40000)),
            notes: None,
            is_active: true,
            created_at: chrono::Utc::now(),
        };
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let stmt = build_party_statement(
            party,
            d,
            d,
            Decimal::from(50000),
            vec![
                RawPartyEntry {
                    voucher_id: Uuid::new_v4(),
                    date: d,
                    voucher_no: "RC-00001".into(),
                    voucher_type: VoucherType::Receipt,
                    payment_mode: PaymentMode::Cash,
                    reference_no: None,
                    narration: "Partial recovery".into(),
                    notes: "Paid at counter".into(),
                    trade_details: None,
                    debit: Decimal::ZERO,
                    credit: Decimal::from(20000),
                    status: VoucherStatus::Posted,
                },
                RawPartyEntry {
                    voucher_id: Uuid::new_v4(),
                    date: d,
                    voucher_no: "SL-00001".into(),
                    voucher_type: VoucherType::Journal,
                    payment_mode: PaymentMode::BankTransfer,
                    reference_no: Some("SL-00001".into()),
                    narration: "Direct Sale SL-00001".into(),
                    notes: "Morning dispatch".into(),
                    trade_details: Some(TradeLedgerDetail {
                        trade_mode: TradeMode::DirectSale,
                        bill_no: "SL-00001".into(),
                        lines: vec![TradeLine::compute(
                            "Alphonso Mango".into(),
                            Some("L-01".into()),
                            20,
                            Decimal::from(210),
                            Decimal::from(10),
                            Decimal::ZERO,
                            Decimal::from(140),
                        )],
                        charges: vec![TradeCharge {
                            label: "Loading Charges".into(),
                            side: ChargeSide::AddToBuyer,
                            amount: Decimal::from(200),
                        }],
                        notes: Some("Morning dispatch".into()),
                    }),
                    debit: Decimal::from(28000),
                    credit: Decimal::ZERO,
                    status: VoucherStatus::Posted,
                },
            ],
        );
        let bytes = render_party_statement_pdf(&firm, &stmt, false, false, PageSize::A4);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("LEDGER STATEMENT"));

        let detailed = render_party_statement_pdf(&firm, &stmt, true, true, PageSize::A4);
        assert!(detailed.starts_with(b"%PDF-1.4"));
        assert!(detailed.ends_with(b"%%EOF\n"));
        let detailed_text = String::from_utf8_lossy(&detailed);
        assert!(detailed_text.contains("PURCHASE & SALE LEDGER"));
        assert!(detailed_text.contains("Alphonso Mango"));
        assert!(!detailed_text.contains("RC-00001"));
    }

    #[test]
    fn renders_trade_pdf_and_thermal() {
        use counts_core::{Trade, TradeCharge, TradeLine};
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Sample Mandi Firm".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let trade = Trade {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            bill_no: 1,
            bill_prefix: "CB".into(),
            trade_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            trade_mode: TradeMode::CommissionAgency,
            seller_party_id: Some(Uuid::new_v4()),
            seller_name: Some("Ramesh Patil".into()),
            buyer_party_id: Some(Uuid::new_v4()),
            buyer_name: Some("Fresh Mart".into()),
            gross_amount: Decimal::from(28000),
            total_charges: Decimal::from(1960),
            net_amount: Decimal::from(26320),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: chrono::Utc::now(),
            lines: vec![TradeLine::compute(
                "Alphonso Mango".into(),
                Some("L-01".into()),
                20,
                Decimal::from(210),
                Decimal::from(10),
                Decimal::ZERO,
                Decimal::from(140),
            )],
            charges: vec![
                TradeCharge {
                    label: "Commission (6%)".into(),
                    side: ChargeSide::DeductFromSeller,
                    amount: Decimal::from(1680),
                },
                TradeCharge {
                    label: "Mandi Tax (1%)".into(),
                    side: ChargeSide::AddToBuyer,
                    amount: Decimal::from(280),
                },
            ],
        };
        let pdf_bytes = render_trade_pdf(&firm, &trade, PageSize::A5);
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&pdf_bytes).contains("CB-00001"));

        let slip = crate::thermal::render_trade_text(&firm, &trade, crate::ThermalWidth::Mm80);
        assert!(slip.contains("Alphonso Mango"));
        assert!(slip.contains("BUYER TOTAL"));

        // 30 line items on A5 (half of A4) must split across multiple pages without dropping lines
        let mut big_trade = trade.clone();
        big_trade.lines = (1..=30)
            .map(|idx| TradeLine {
                commodity_name: format!("Lot Fruit #{idx:02}"),
                lot_no: Some(format!("L-{idx}")),
                bags_or_crates: 5,
                gross_weight: Decimal::from(52),
                tare_weight: Decimal::from(2),
                net_weight: Decimal::from(50),
                rate: Decimal::from(100),
                amount: Decimal::from(5000),
            })
            .collect();
        let multi_pdf = render_trade_pdf(&firm, &big_trade, PageSize::A5);
        let multi_text = String::from_utf8_lossy(&multi_pdf);
        assert!(multi_pdf.starts_with(b"%PDF-1.4"));
        assert!(multi_text.contains("Lot Fruit #01"));
        assert!(multi_text.contains("Lot Fruit #30"));
        assert!(multi_text.contains("Page 2"));
    }

    #[test]
    fn renders_crate_balance_pdf() {
        use counts_core::PartyType;
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Sample Mandi Firm".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let bal = PartyCrateBalance {
            party_id: Uuid::new_v4(),
            party_name: "Fresh Mart".into(),
            party_type: PartyType::Buyer,
            crate_type_id: Uuid::new_v4(),
            crate_type_name: "Plastic Crate (20 kg)".into(),
            deposit_rate: Decimal::from(150),
            issued_qty: 35,
            returned_qty: 15,
            lost_qty: 0,
            pending_qty: 20,
            deposit_value: Decimal::from(3000),
        };
        let summary = CrateOverviewSummary {
            total_pending: 20,
            total_deposit_value: Decimal::from(3000),
            parties_holding: 1,
            issued_today: 35,
            returned_today: 15,
        };
        let bytes = render_crate_balance_pdf(
            &firm,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            &summary,
            &[bal],
            PageSize::A4,
        );
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&bytes).contains("CRATE & BOX REPORT"));
    }

    #[test]
    fn renders_mis_batches_pdf() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Sample Mandi Firm".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let batch = BatchRecord {
            trade_id: Uuid::new_v4(),
            bill_no: "CB-00001".into(),
            trade_date: d,
            trade_mode: TradeMode::CommissionAgency,
            status: TradeStatus::Posted,
            lot_no: Some("L-01".into()),
            commodity_name: "Alphonso Mango".into(),
            seller_name: Some("Ramesh Patil".into()),
            buyer_name: Some("Fresh Mart".into()),
            bags_or_crates: 20,
            gross_weight: Decimal::from(210),
            tare_weight: Decimal::from(10),
            net_weight: Decimal::from(200),
            rate: Decimal::from(140),
            line_amount: Decimal::from(28000),
        };
        let summary = MisSummary {
            total_batches: 1,
            total_pkgs: 20,
            total_net_weight: Decimal::from(200),
            commission_gross: Decimal::from(28000),
            total_charges_arhat: Decimal::from(1960),
            ..Default::default()
        };
        let bytes = render_mis_batches_pdf(&firm, d, d, &summary, &[batch], PageSize::A4);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&bytes).contains("MIS BATCH REPORT"));
    }

    #[test]
    fn renders_day_summary_pdf() {
        use counts_core::DayPurchaseSaleSummary;
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Sample Mandi Firm".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let report = DaySummaryReport {
            date: d,
            summary: DayPurchaseSaleSummary {
                total_purchase_value: Decimal::from(26320),
                total_sale_value: Decimal::from(28280),
                patti_commission_spread: Decimal::from(1960),
                closing_balance: Decimal::from(54000),
                ..Default::default()
            },
            purchases: vec![DayTradeRow {
                trade_id: Uuid::new_v4(),
                bill_no: "CB-00001".into(),
                trade_mode: TradeMode::CommissionAgency,
                party_name: "Ramesh Patil".into(),
                items_summary: "Alphonso Mango (20)".into(),
                total_pkgs: 20,
                total_weight: Decimal::from(200),
                gross_amount: Decimal::from(28000),
                charges_amount: Decimal::from(-1680),
                net_amount: Decimal::from(26320),
                status: TradeStatus::Posted,
            }],
            sales: vec![DayTradeRow {
                trade_id: Uuid::new_v4(),
                bill_no: "CB-00001".into(),
                trade_mode: TradeMode::CommissionAgency,
                party_name: "Fresh Mart".into(),
                items_summary: "Alphonso Mango (20)".into(),
                total_pkgs: 20,
                total_weight: Decimal::from(200),
                gross_amount: Decimal::from(28000),
                charges_amount: Decimal::from(280),
                net_amount: Decimal::from(28280),
                status: TradeStatus::Posted,
            }],
            commodities: Vec::new(),
        };
        let bytes = render_day_summary_pdf(&firm, &report, PageSize::A4);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&bytes).contains("DAY SUMMARY"));
    }

    #[test]
    fn renders_ageing_and_financial_pdfs() {
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Sample Mandi Firm".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let d = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let ageing = counts_core::build_ageing_report(d, &[], &[], &[]);
        let ab = render_ageing_pdf(&firm, &ageing, None, PageSize::A4);
        assert!(ab.starts_with(b"%PDF-1.4") && ab.ends_with(b"%%EOF\n"));

        let fin = counts_core::build_financial_reports(d, d, &[], &[], &[]);
        for kind in [
            FinancialPdfKind::ProfitAndLoss,
            FinancialPdfKind::BalanceSheet,
            FinancialPdfKind::ScheduleIii,
            FinancialPdfKind::CashFlow,
            FinancialPdfKind::TrialBalance,
            FinancialPdfKind::ExpenseBreakdown,
        ] {
            let b = render_financial_report_pdf(&firm, &fin, kind, PageSize::A4);
            assert!(b.starts_with(b"%PDF-1.4") && b.ends_with(b"%%EOF\n"));
        }
    }

    #[test]
    fn renders_credit_note_pdf() {
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Sample Mandi Firm".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let note = CreditNote {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            note_no: 7,
            note_prefix: "CN".into(),
            note_date: NaiveDate::from_ymd_opt(2027, 1, 2).unwrap(),
            note_type: counts_core::CreditNoteType::SaleReturn,
            party_id: Uuid::new_v4(),
            party_name: "Fresh Mart".into(),
            original_trade_id: None,
            original_bill_no: Some("SL-00012".into()),
            amount: Decimal::from(2400),
            reason: "Spoiled crates".into(),
            notes: "Checked at gate".into(),
            voucher_id: None,
            status: CreditNoteStatus::Posted,
            void_reason: None,
            created_by: "admin".into(),
            workstation: Some("counter-1".into()),
            created_at: chrono::Utc::now(),
        };
        let bytes = render_credit_note_pdf(&firm, &note, PageSize::A5);
        assert!(bytes.starts_with(b"%PDF-1.4") && bytes.ends_with(b"%%EOF\n"));
        let txt = String::from_utf8_lossy(&bytes);
        assert!(txt.contains("CREDIT NOTE"));
        assert!(txt.contains("CN-00007"));
    }
