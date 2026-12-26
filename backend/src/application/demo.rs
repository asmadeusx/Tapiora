use serde_json::json;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

async fn insert_location(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    parent_id: Option<Uuid>,
    kind: &str,
    name: &str,
    code: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO locations (id, parent_id, type, name, code)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(parent_id)
    .bind(kind)
    .bind(name)
    .bind(code)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insert_employee(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    full_name: &str,
    position: &str,
    department_id: Uuid,
    tab_number: &str,
    email: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO employees (id, full_name, position, department_id, tab_number, email)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(full_name)
    .bind(position)
    .bind(department_id)
    .bind(tab_number)
    .bind(email)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_asset(
    tx: &mut Transaction<'_, Postgres>,
    admin_id: Uuid,
    short_code: &str,
    inventory_number: Option<&str>,
    serial_number: Option<&str>,
    name: &str,
    kind: &str,
    manufacturer: &str,
    model: &str,
    status: &str,
    location_id: Uuid,
    employee_id: Option<Uuid>,
    department_id: Option<Uuid>,
    purchase_date: Option<&str>,
    warranty_until: Option<&str>,
    cost: i64,
    notes: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO assets (
            id, short_code, inventory_number, serial_number, name, type,
            manufacturer, model, status, location_id, employee_id, department_id,
            purchase_date, warranty_until, cost, cost_currency, notes
         )
         VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
            $13::date, $14::date, $15, 'RUB', $16
         )",
    )
    .bind(id)
    .bind(short_code)
    .bind(inventory_number)
    .bind(serial_number)
    .bind(name)
    .bind(kind)
    .bind(manufacturer)
    .bind(model)
    .bind(status)
    .bind(location_id)
    .bind(employee_id)
    .bind(department_id)
    .bind(purchase_date)
    .bind(warranty_until)
    .bind(cost)
    .bind(notes)
    .execute(&mut **tx)
    .await?;

    if employee_id.is_some() || department_id.is_some() {
        sqlx::query(
            "INSERT INTO assignments (id, asset_id, employee_id, department_id, location_id, reason)
             VALUES ($1, $2, $3, $4, $5, 'Первичное закрепление')",
        )
        .bind(Uuid::now_v7())
        .bind(id)
        .bind(employee_id)
        .bind(department_id)
        .bind(location_id)
        .execute(&mut **tx)
        .await?;
    }

    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'asset', $2, 'created', $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(admin_id)
    .bind(json!({ "short_code": short_code, "demo": true }))
    .execute(&mut **tx)
    .await?;

    Ok(id)
}

/// Demo data: holding «Рога и Копыта», 2 legal entities, offices, rooms,
/// departments, workplaces, 4 employees and 9 assets.
pub async fn seed_demo(
    tx: &mut Transaction<'_, Postgres>,
    admin_id: Uuid,
) -> Result<(), sqlx::Error> {
    let holding = Uuid::now_v7();
    let roga = Uuid::now_v7();
    let koputa = Uuid::now_v7();
    let office_push = Uuid::now_v7();
    let office_kol = Uuid::now_v7();
    let room1 = Uuid::now_v7();
    let room2 = Uuid::now_v7();
    let dept_buh = Uuid::now_v7();
    let dept_rev = Uuid::now_v7();
    let dept_sales = Uuid::now_v7();
    let dept_purch = Uuid::now_v7();
    let wp_123 = Uuid::now_v7();
    let wp_125 = Uuid::now_v7();
    let wp_321 = Uuid::now_v7();
    let wp_344 = Uuid::now_v7();
    let wp_555 = Uuid::now_v7();
    let wp_643 = Uuid::now_v7();
    let repair = Uuid::now_v7();
    let warehouse = Uuid::now_v7();

    insert_location(tx, holding, None, "holding", "ГК «Рога и Копыта»", None).await?;
    insert_location(
        tx,
        roga,
        Some(holding),
        "legal_entity",
        "ООО Рога",
        Some("RG"),
    )
    .await?;
    insert_location(
        tx,
        koputa,
        Some(holding),
        "legal_entity",
        "ООО Копыта",
        Some("KP"),
    )
    .await?;

    insert_location(
        tx,
        office_push,
        Some(roga),
        "office",
        "Офис на Пушкинской",
        None,
    )
    .await?;
    insert_location(tx, room1, Some(office_push), "room", "Кабинет 1", Some("1")).await?;
    insert_location(tx, dept_buh, Some(room1), "department", "Бухгалтерия", None).await?;
    insert_location(
        tx,
        wp_123,
        Some(dept_buh),
        "workplace",
        "РМ-123",
        Some("123"),
    )
    .await?;
    insert_location(
        tx,
        wp_125,
        Some(dept_buh),
        "workplace",
        "РМ-125",
        Some("125"),
    )
    .await?;
    insert_location(tx, dept_rev, Some(room1), "department", "Ревизоры", None).await?;
    insert_location(
        tx,
        wp_321,
        Some(dept_rev),
        "workplace",
        "РМ-321",
        Some("321"),
    )
    .await?;

    insert_location(
        tx,
        office_kol,
        Some(koputa),
        "office",
        "Офис на Колотушкина",
        None,
    )
    .await?;
    insert_location(tx, room2, Some(office_kol), "room", "Кабинет 2", Some("2")).await?;
    insert_location(
        tx,
        dept_sales,
        Some(room2),
        "department",
        "Отдел продаж",
        None,
    )
    .await?;
    insert_location(
        tx,
        wp_344,
        Some(dept_sales),
        "workplace",
        "РМ-344",
        Some("344"),
    )
    .await?;
    insert_location(
        tx,
        wp_555,
        Some(dept_sales),
        "workplace",
        "РМ-555",
        Some("555"),
    )
    .await?;
    insert_location(
        tx,
        dept_purch,
        Some(room2),
        "department",
        "Отдел закупок",
        None,
    )
    .await?;
    insert_location(
        tx,
        wp_643,
        Some(dept_purch),
        "workplace",
        "РМ-643",
        Some("643"),
    )
    .await?;

    insert_location(tx, repair, Some(holding), "repair", "Ремонт", None).await?;
    insert_location(tx, warehouse, Some(holding), "warehouse", "Склад", None).await?;

    let emp_ivanov = Uuid::now_v7();
    let emp_petrova = Uuid::now_v7();
    let emp_sidorov = Uuid::now_v7();
    let emp_kuznetsova = Uuid::now_v7();
    insert_employee(
        tx,
        emp_ivanov,
        "Иванов Иван Иванович",
        "Главный бухгалтер",
        dept_buh,
        "1001",
        "ivanov@example.org",
    )
    .await?;
    insert_employee(
        tx,
        emp_petrova,
        "Петрова Мария Сергеевна",
        "Бухгалтер",
        dept_buh,
        "1002",
        "petrova@example.org",
    )
    .await?;
    insert_employee(
        tx,
        emp_sidorov,
        "Сидоров Сергей Петрович",
        "Менеджер по продажам",
        dept_sales,
        "1003",
        "sidorov@example.org",
    )
    .await?;
    insert_employee(
        tx,
        emp_kuznetsova,
        "Кузнецова Анна Андреевна",
        "Специалист по закупкам",
        dept_purch,
        "1004",
        "kuznetsova@example.org",
    )
    .await?;

    insert_asset(
        tx,
        admin_id,
        "A-000001",
        Some("RG000001"),
        Some("SN-RG-001"),
        "Ноутбук Dell Latitude 5540",
        "laptop",
        "Dell",
        "Latitude 5540",
        "in_use",
        wp_123,
        Some(emp_ivanov),
        None,
        Some("2024-02-10"),
        Some("2027-02-10"),
        85000,
        None,
    )
    .await?;
    insert_asset(
        tx,
        admin_id,
        "A-000002",
        Some("RG000002"),
        Some("SN-RG-002"),
        "ПК Intel NUC 13",
        "pc",
        "Intel",
        "NUC 13 Pro",
        "in_use",
        wp_125,
        Some(emp_petrova),
        None,
        Some("2024-06-01"),
        Some("2026-12-31"),
        62000,
        None,
    )
    .await?;
    insert_asset(
        tx,
        admin_id,
        "A-000003",
        Some("RG000003"),
        None,
        "Монитор Dell P2422H",
        "monitor",
        "Dell",
        "P2422H",
        "in_use",
        wp_321,
        None,
        Some(dept_rev),
        Some("2024-04-15"),
        Some("2027-05-01"),
        24000,
        None,
    )
    .await?;
    insert_asset(
        tx,
        admin_id,
        "A-000004",
        Some("KP000001"),
        None,
        "Принтер HP LaserJet Pro",
        "printer",
        "HP",
        "LaserJet Pro M404dn",
        "storage",
        warehouse,
        None,
        None,
        Some("2023-11-20"),
        Some("2026-11-20"),
        35000,
        None,
    )
    .await?;
    insert_asset(
        tx,
        admin_id,
        "A-000005",
        Some("KP000002"),
        Some("SN-KP-005"),
        "МФУ Kyocera ECOSYS",
        "mfp",
        "Kyocera",
        "ECOSYS M2540dn",
        "repair",
        repair,
        None,
        None,
        Some("2023-03-12"),
        Some("2026-03-12"),
        120000,
        Some("Передан в ремонт"),
    )
    .await?;
    insert_asset(
        tx,
        admin_id,
        "A-000006",
        None,
        None,
        "ИБП APC Back-UPS 650",
        "ups",
        "APC",
        "Back-UPS 650",
        "in_use",
        wp_344,
        Some(emp_sidorov),
        None,
        Some("2024-09-05"),
        Some("2027-09-05"),
        9000,
        None,
    )
    .await?;
    insert_asset(
        tx,
        admin_id,
        "A-000007",
        Some("RG000004"),
        Some("SN-RG-007"),
        "Сервер Dell PowerEdge T150",
        "server",
        "Dell",
        "PowerEdge T150",
        "in_use",
        room1,
        None,
        Some(dept_buh),
        Some("2024-01-20"),
        Some("2028-01-01"),
        450000,
        None,
    )
    .await?;
    insert_asset(
        tx,
        admin_id,
        "A-000008",
        Some("RG000005"),
        None,
        "Коммутатор Cisco Catalyst 1200",
        "switch",
        "Cisco",
        "Catalyst 1200",
        "in_use",
        room1,
        None,
        Some(dept_buh),
        Some("2024-01-20"),
        Some("2028-01-01"),
        65000,
        None,
    )
    .await?;
    insert_asset(
        tx,
        admin_id,
        "A-000009",
        None,
        None,
        "IP-телефон Yealink T31P",
        "phone",
        "Yealink",
        "T31P",
        "written_off",
        warehouse,
        None,
        None,
        Some("2021-05-10"),
        Some("2024-05-10"),
        6500,
        Some("Списан"),
    )
    .await?;

    Ok(())
}
