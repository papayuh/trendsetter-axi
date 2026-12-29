//! Decode flat Parquet tables without Arrow or an external executable.

use ::parquet::basic::{LogicalType, Repetition, TimeUnit};
use ::parquet::file::reader::{ChunkReader, FileReader, SerializedFileReader};
use ::parquet::record::Field;

use crate::data::{unique_names, Column, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::time::{Written, DAY_MS};

pub(super) fn read<R: ChunkReader + 'static>(source: R, name: &str) -> Result<Table> {
    let decode_error = |e| Error::new(format!("cannot read Parquet {name}: {e}"));
    let reader = SerializedFileReader::new(source).map_err(decode_error)?;
    let schema = reader.metadata().file_metadata().schema().get_fields();
    for col in schema {
        if !col.is_primitive() || col.get_basic_info().repetition() == Repetition::REPEATED {
            return Err(Error::new(format!(
                "cannot read Parquet {name}: nested column {} is not supported",
                col.name()
            )));
        }
    }
    let names = unique_names(schema.iter().map(|c| c.name().to_string()).collect());
    let mut columns: Vec<Column> = names
        .into_iter()
        .map(|name| Column {
            name,
            kind: Kind::Number,
            values: Vec::new(),
            unit: None,
        })
        .collect();
    let mut row_count = 0;
    for row in reader.get_row_iter(None).map_err(decode_error)? {
        let fields = row.map_err(decode_error)?.into_columns();
        for ((column, col), (_, field)) in columns.iter_mut().zip(schema).zip(fields) {
            let logical = col.get_basic_info().logical_type_ref();
            let value = value(field, logical).ok_or_else(|| {
                Error::new(format!(
                    "cannot read Parquet {name}: unsupported values in column {}",
                    column.name
                ))
            })?;
            match &value {
                Value::Text(_) => column.kind = Kind::Text,
                Value::Time { .. } => column.kind = Kind::Time,
                _ => {}
            }
            column.values.push(value);
        }
        row_count += 1;
    }
    if row_count == 0 || columns.is_empty() {
        return Err(Error::new(format!("Parquet {name} has no data rows")));
    }
    Ok(Table {
        columns,
        row_count,
        source_name: name.to_string(),
        notes: Vec::new(),
        lines: Vec::new(),
        log_x: None,
        log_line: None,
        log_blank: None,
    })
}

fn value(field: Field, logical: Option<&LogicalType>) -> Option<Value> {
    let timestamp = |ms, naive| Value::Time {
        ms,
        naive,
        offset: (!naive).then_some(0),
        written: Written::Date,
    };
    let naive = matches!(
        logical,
        Some(LogicalType::Timestamp {
            is_adjusted_to_u_t_c: false,
            ..
        })
    );
    let nanos = matches!(
        logical,
        Some(LogicalType::Timestamp {
            unit: TimeUnit::NANOS,
            ..
        })
    );
    let number = match field {
        Field::Null => return Some(Value::Null),
        Field::Bool(b) => return Some(Value::Text(b.to_string())),
        Field::Str(s) => return Some(Value::Text(s)),
        Field::Date(d) => return Some(timestamp(i64::from(d) * DAY_MS, true)),
        Field::TimestampMillis(ms) => return Some(timestamp(ms, naive)),
        Field::TimestampMicros(us) => return Some(timestamp(us.div_euclid(1000), naive)),
        Field::Long(ns) if nanos => return Some(timestamp(ns.div_euclid(1_000_000), naive)),
        Field::Byte(v) => f64::from(v),
        Field::Short(v) => f64::from(v),
        Field::Int(v) => f64::from(v),
        Field::Long(v) => v as f64,
        Field::UByte(v) => f64::from(v),
        Field::UShort(v) => f64::from(v),
        Field::UInt(v) => f64::from(v),
        Field::ULong(v) => v as f64,
        Field::Float16(v) => v.to_f64(),
        Field::Float(v) => f64::from(v),
        Field::Double(v) => v,
        Field::Decimal(v) => {
            let bytes = v.data();
            let sign = if bytes.first().is_some_and(|b| b & 0x80 != 0) {
                -1.0
            } else {
                0.0
            };
            bytes.iter().fold(sign, |n, &b| n * 256.0 + f64::from(b))
                * 10f64.powf(-f64::from(v.scale()))
        }
        _ => return None,
    };
    Some(if number.is_finite() {
        Value::Num(number)
    } else {
        Value::Null
    })
}
