use crate::ast::{Declaration, ModeRef, Module, Param, Program, VisibilityKind};
use crate::lexer::Span;
use crate::modes::{ComponentVisibility, FieldInfo, ModeTable, StructMode};
use crate::types::{self, ModeId, ProcType, Type};
use std::collections::{HashMap, HashSet};

use super::{walk_nested_modules, Error, ModuleInterface, MoretaSource};

type ModeBuildResult = (
    ModeTable,
    Vec<HashMap<String, Type>>,
    HashMap<Span, HashMap<String, Type>>,
    HashMap<crate::types::MoretaId, MoretaSource>,
    HashMap<String, Type>,
);

pub(super) fn build_modes(program: &Program) -> Result<ModeBuildResult, Error> {
    let mut table = ModeTable::default();
    for (name, elements) in [
        (
            "USAGE",
            vec![("READONLY", 0), ("WRITEONLY", 1), ("READWRITE", 2)],
        ),
        ("WHERE", vec![("FIRST", 0), ("SAME", 1), ("LAST", 2)]),
    ] {
        table.sets.push(crate::modes::SetMode {
            name: name.to_owned(),
            path: None,
            package: usize::MAX,
            module: usize::MAX,
            package_name: None,
            module_name: None,
            elements: elements
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
        });
    }
    let mut top_maps: Vec<HashMap<String, Type>> = vec![HashMap::new(); program.modules.len()];
    let mut span_maps = HashMap::new();
    let mut moreta_sources = HashMap::new();
    // Program-level mode definitions are visible to every module. They are built
    // once with a synthetic "no module" owner (`usize::MAX`) and seeded into each
    // module's mode map.
    let mut global = HashMap::new();
    let mut global_resolution = HashMap::new();
    for mode_def in &program.mode_declarations {
        let ty = build_mode_definition(
            mode_def,
            usize::MAX,
            0,
            None,
            None,
            None,
            &mut global_resolution,
            &HashMap::new(),
            &mut table,
            &mut moreta_sources,
        )?;
        if let Type::Moreta(id) = ty {
            for component in &table.moretas[id.0].components {
                if let crate::modes::MoretaComponent::Mode { name, ty, .. } = component {
                    global.insert(name.clone(), *ty);
                    global_resolution.insert(name.clone(), *ty);
                    let leaf = name.rsplit('!').next().unwrap_or(name);
                    global.entry(leaf.to_owned()).or_insert(*ty);
                    global_resolution.entry(leaf.to_owned()).or_insert(*ty);
                }
            }
        }
        if let Some(existing) = global.get(&mode_def.name) {
            if *existing != ty {
                return Err(Error::new(
                    mode_def.span,
                    format!("duplicate program-level mode `{}`", mode_def.name),
                ));
            }
        } else {
            global.insert(mode_def.name.clone(), ty);
            global_resolution.insert(mode_def.name.clone(), ty);
        }
    }
    // Modes already built by earlier modules. A seized mode can be used in local
    // mode definitions such as NEWMODE Line = STRUCT (a Point, b Point).
    let mut seen_modes: HashMap<String, Vec<Type>> = HashMap::new();
    for (name, ty) in &global {
        seen_modes.entry(name.clone()).or_default().push(*ty);
    }
    let order = mode_build_order(program)?;

    for &index in &order {
        let module = &program.modules[index];
        let mut local = global.clone();
        let mut resolution = global_resolution.clone();
        let seized = seized_mode_names(&module.declarations);
        for name in &seized {
            if let Some(types) = seen_modes.get(*name) {
                if let [ty] = types.as_slice() {
                    resolution.insert((*name).to_owned(), *ty);
                }
            }
        }
        let mut predeclared = HashMap::new();
        predeclare_struct_modes(
            &module.declarations,
            index,
            module.package,
            module.package_name.clone(),
            module.name.clone(),
            &mut resolution,
            &mut predeclared,
            &mut table,
        );
        process_module_modes(
            module,
            index,
            module.package,
            module.package_name.clone(),
            &mut local,
            &mut resolution,
            &predeclared,
            &mut table,
            &mut span_maps,
            &mut moreta_sources,
        )?;
        for (name, ty) in &local {
            seen_modes.entry(name.clone()).or_default().push(*ty);
        }
        top_maps[index] = local;
    }
    finalize_variant_structs(&mut table)?;
    detect_structure_cycles(&table)?;

    Ok((table, top_maps, span_maps, moreta_sources, global))
}

fn seized_mode_names(declarations: &[Declaration]) -> HashSet<&str> {
    declarations
        .iter()
        .filter_map(|declaration| match declaration {
            Declaration::Visibility(visibility) if visibility.kind == VisibilityKind::Seize => {
                Some(visibility)
            }
            _ => None,
        })
        .flat_map(|visibility| visibility.names.iter())
        .map(|name| name.name.as_str())
        .collect()
}

fn mode_build_order(program: &Program) -> Result<Vec<usize>, Error> {
    let mut declarations: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, module) in program.modules.iter().enumerate() {
        for declaration in &module.declarations {
            if let Declaration::Mode(mode_def) = declaration {
                declarations
                    .entry(mode_def.name.as_str())
                    .or_default()
                    .push(index);
            }
        }
    }
    let mut dependencies: Vec<Vec<usize>> = vec![Vec::new(); program.modules.len()];
    for (index, module) in program.modules.iter().enumerate() {
        let mut seen = HashSet::new();
        for name in seized_mode_names(&module.declarations) {
            let Some(sources) = declarations.get(name) else {
                continue;
            };
            if let [source] = sources.as_slice() {
                if *source != index && seen.insert(*source) {
                    dependencies[index].push(*source);
                }
            }
        }
    }

    fn visit(
        index: usize,
        dependencies: &[Vec<usize>],
        visiting: &mut HashSet<usize>,
        done: &mut HashSet<usize>,
        order: &mut Vec<usize>,
    ) -> Result<(), Error> {
        if done.contains(&index) {
            return Ok(());
        }
        if !visiting.insert(index) {
            return Err(Error::new(
                Span::new(crate::lexer::SourceId(0), 0, 0),
                "cyclic seized-mode dependency between modules",
            ));
        }
        for dependency in &dependencies[index] {
            visit(*dependency, dependencies, visiting, done, order)?;
        }
        visiting.remove(&index);
        done.insert(index);
        order.push(index);
        Ok(())
    }

    let mut order = Vec::with_capacity(program.modules.len());
    let mut visiting = HashSet::new();
    let mut done = HashSet::new();
    for index in 0..program.modules.len() {
        visit(index, &dependencies, &mut visiting, &mut done, &mut order)?;
    }
    Ok(order)
}

#[allow(clippy::too_many_arguments)]
fn process_module_modes(
    module: &Module,
    top: usize,
    top_package: usize,
    top_package_name: Option<String>,
    local: &mut HashMap<String, Type>,
    resolution: &mut HashMap<String, Type>,
    predeclared: &HashMap<String, ModeId>,
    table: &mut ModeTable,
    span_maps: &mut HashMap<Span, HashMap<String, Type>>,
    moreta_sources: &mut HashMap<crate::types::MoretaId, MoretaSource>,
) -> Result<(), Error> {
    for declaration in &module.declarations {
        let Declaration::Mode(mode_def) = declaration else {
            continue;
        };

        let ty = build_mode_definition(
            mode_def,
            top,
            top_package,
            top_package_name.clone(),
            module.name.clone(),
            None,
            resolution,
            predeclared,
            table,
            moreta_sources,
        )?;
        if let Type::Moreta(id) = ty {
            for component in &table.moretas[id.0].components {
                if let crate::modes::MoretaComponent::Mode { name, ty, .. } = component {
                    if name.contains('!') {
                        local.insert(name.clone(), *ty);
                    }
                }
            }
        }

        if let Some(existing) = local.get(&mode_def.name) {
            if *existing != ty {
                return Err(Error::new(
                    mode_def.span,
                    format!("duplicate mode `{}`", mode_def.name),
                ));
            }
        } else {
            local.insert(mode_def.name.clone(), ty);
        }
        resolution.insert(mode_def.name.clone(), ty);
    }

    span_maps.insert(module.span, local.clone());

    walk_nested_modules(&module.actions, &mut |child| {
        let mut child_local = HashMap::new();
        let mut child_resolution = resolution.clone();
        process_module_modes(
            child,
            top,
            top_package,
            top_package_name.clone(),
            &mut child_local,
            &mut child_resolution,
            &HashMap::new(),
            table,
            span_maps,
            moreta_sources,
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn predeclare_struct_modes(
    declarations: &[Declaration],
    top: usize,
    top_package: usize,
    top_package_name: Option<String>,
    module_name: Option<String>,
    resolution: &mut HashMap<String, Type>,
    predeclared: &mut HashMap<String, ModeId>,
    table: &mut ModeTable,
) {
    for declaration in declarations {
        let Declaration::Mode(mode_def) = declaration else {
            continue;
        };
        if !matches!(
            mode_def.body,
            crate::ast::ModeDefinitionBody::Struct(_)
                | crate::ast::ModeDefinitionBody::VariantStruct(_)
        ) {
            continue;
        }
        let id = ModeId(table.modes.len());
        table.modes.push(StructMode {
            name: mode_def.name.clone(),
            path: None,
            span: Some(mode_def.span),
            package: top_package,
            module: top,
            package_name: top_package_name.clone(),
            module_name: module_name.clone(),
            fields: Vec::new(),
            variant: None,
            forbidden: std::collections::HashSet::new(),
        });
        predeclared.insert(mode_def.name.clone(), id);
        resolution.insert(mode_def.name.clone(), Type::Struct(id));
    }
}

fn detect_structure_cycles(table: &ModeTable) -> Result<(), Error> {
    fn visit(
        index: usize,
        table: &ModeTable,
        visiting: &mut HashSet<usize>,
        done: &mut HashSet<usize>,
    ) -> Result<(), Error> {
        if done.contains(&index) {
            return Ok(());
        }
        if !visiting.insert(index) {
            let mode = &table.modes[index];
            return Err(Error::new(
                mode.span
                    .unwrap_or_else(|| crate::lexer::Span::new(crate::lexer::SourceId(0), 0, 0)),
                format!(
                    "structure mode `{}` is recursively embedded without REF/ROW indirection",
                    mode.name
                ),
            ));
        }
        for field in &table.modes[index].fields {
            let mut targets = Vec::new();
            collect_value_struct_targets(field.ty, &mut targets);
            for target in targets {
                visit(target.0, table, visiting, done)?;
            }
        }
        visiting.remove(&index);
        done.insert(index);
        Ok(())
    }

    fn collect_value_struct_targets(ty: Type, out: &mut Vec<ModeId>) {
        match ty {
            Type::Struct(id) => out.push(id),
            Type::Array(array) => collect_value_struct_targets(array.element.ty(), out),
            Type::MultiArray(array) => collect_value_struct_targets(array.element.ty(), out),
            Type::DynamicArray { element, .. } => collect_value_struct_targets(element.ty(), out),
            _ => {}
        }
    }

    let mut done = HashSet::new();
    for index in 0..table.modes.len() {
        let mut visiting = HashSet::new();
        visit(index, table, &mut visiting, &mut done)?;
    }
    Ok(())
}

fn resolve_struct_field_defs(
    fields: &[crate::ast::FieldDef],
    resolution: &HashMap<String, Type>,
    names: &mut HashSet<String>,
) -> Result<Vec<FieldInfo>, Error> {
    let mut infos = Vec::with_capacity(fields.len());
    for field in fields {
        if !names.insert(field.name.clone()) {
            return Err(Error::new(
                field.span,
                format!("duplicate field `{}`", field.name),
            ));
        }
        let ty = resolve_mode_with(&field.mode, resolution)?;
        infos.push(FieldInfo {
            name: field.name.clone(),
            ty,
        });
    }
    Ok(infos)
}

fn finalize_variant_structs(table: &mut ModeTable) -> Result<(), Error> {
    for id in 0..table.modes.len() {
        let Some(variant) = table.modes[id].variant.clone() else {
            continue;
        };
        let mut flat = Vec::new();
        for item in &variant.items {
            match item {
                crate::modes::VariantItem::Fixed(info) => flat.push(info.clone()),
                crate::modes::VariantItem::Variant(index) => {
                    let occurrence = &variant.occurrences[*index];
                    for alternative in &occurrence.alternatives {
                        flat.extend(alternative.fields.iter().cloned());
                    }
                    flat.extend(occurrence.else_fields.iter().cloned());
                }
            }
        }
        table.modes[id].fields = flat;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_mode_definition(
    mode_def: &crate::ast::ModeDefinition,
    top: usize,
    top_package: usize,
    top_package_name: Option<String>,
    module_name: Option<String>,
    mode_path: Option<String>,
    resolution: &mut HashMap<String, Type>,
    predeclared: &HashMap<String, ModeId>,
    table: &mut ModeTable,
    moreta_sources: &mut HashMap<crate::types::MoretaId, MoretaSource>,
) -> Result<Type, Error> {
    let ty = match &mode_def.body {
        crate::ast::ModeDefinitionBody::Struct(fields) => {
            let id = if mode_path.is_none() {
                predeclared.get(&mode_def.name).copied()
            } else {
                None
            }
            .unwrap_or_else(|| {
                let id = ModeId(table.modes.len());
                table.modes.push(StructMode {
                    name: mode_def.name.clone(),
                    path: mode_path.clone(),
                    span: Some(mode_def.span),
                    package: top_package,
                    module: top,
                    package_name: top_package_name.clone(),
                    module_name: module_name.clone(),
                    fields: Vec::new(),
                    variant: None,
                    forbidden: std::collections::HashSet::new(),
                });
                id
            });
            let ty = Type::Struct(id);
            resolution.insert(mode_def.name.clone(), ty);

            let mut field_infos = Vec::with_capacity(fields.len());
            let mut names = std::collections::HashSet::new();
            for field in fields {
                if !names.insert(field.name.clone()) {
                    return Err(Error::new(
                        field.span,
                        format!("duplicate field `{}`", field.name),
                    ));
                }
                let ty = resolve_mode_with(&field.mode, resolution)?;
                field_infos.push(FieldInfo {
                    name: field.name.clone(),
                    ty,
                });
            }
            table.modes[id.0].fields = field_infos;
            Type::Struct(id)
        }
        crate::ast::ModeDefinitionBody::VariantStruct(items) => {
            let id = if mode_path.is_none() {
                predeclared.get(&mode_def.name).copied()
            } else {
                None
            }
            .unwrap_or_else(|| {
                let id = ModeId(table.modes.len());
                table.modes.push(StructMode {
                    name: mode_def.name.clone(),
                    path: mode_path.clone(),
                    span: Some(mode_def.span),
                    package: top_package,
                    module: top,
                    package_name: top_package_name.clone(),
                    module_name: module_name.clone(),
                    fields: Vec::new(),
                    variant: None,
                    forbidden: std::collections::HashSet::new(),
                });
                id
            });
            let ty = Type::Struct(id);
            resolution.insert(mode_def.name.clone(), ty);

            let mut names = HashSet::new();
            let mut fixed_seen: HashMap<String, FieldInfo> = HashMap::new();
            let mut variant_items = Vec::new();
            let mut occurrences = Vec::new();
            let mut tag_names = HashSet::new();
            for item in items {
                match item {
                    crate::ast::StructItem::Fixed(field) => {
                        let mut infos = resolve_struct_field_defs(
                            std::slice::from_ref(field),
                            resolution,
                            &mut names,
                        )?;
                        let info = infos.pop().expect("fixed field info");
                        fixed_seen.insert(info.name.clone(), info.clone());
                        variant_items.push(crate::modes::VariantItem::Fixed(info));
                    }
                    crate::ast::StructItem::Variant(variant) => {
                        for tag in &variant.tags {
                            let Some(tag_field) = fixed_seen.get(tag) else {
                                return Err(Error::new(
                                    variant.span,
                                    format!(
                                        "variant tag `{tag}` must be a fixed field defined before the CASE field"
                                    ),
                                ));
                            };
                            if !(tag_field.ty.is_int()
                                || matches!(tag_field.ty, Type::Bool | Type::Char | Type::WChar))
                            {
                                return Err(Error::new(
                                    variant.span,
                                    format!("variant tag `{tag}` must have a discrete mode"),
                                ));
                            }
                            tag_names.insert(tag.clone());
                        }
                        let mut alternatives = Vec::new();
                        for alternative in &variant.alternatives {
                            if !variant.tags.is_empty()
                                && alternative.labels.len() != variant.tags.len()
                            {
                                return Err(Error::new(
                                    alternative.span,
                                    "variant alternative must provide one case label list per tag",
                                ));
                            }
                            let fields = resolve_struct_field_defs(
                                &alternative.fields,
                                resolution,
                                &mut names,
                            )?;
                            alternatives.push(crate::modes::VariantAlternativeInfo {
                                labels: alternative.labels.clone(),
                                fields,
                            });
                        }
                        let else_fields = resolve_struct_field_defs(
                            &variant.else_fields,
                            resolution,
                            &mut names,
                        )?;
                        let index = occurrences.len();
                        occurrences.push(crate::modes::VariantFieldInfo {
                            tags: variant.tags.clone(),
                            alternatives,
                            else_fields,
                            else_present: variant.else_present,
                        });
                        variant_items.push(crate::modes::VariantItem::Variant(index));
                    }
                }
            }
            let tag_fields = variant_items
                .iter()
                .filter_map(|item| match item {
                    crate::modes::VariantItem::Fixed(info) if tag_names.contains(&info.name) => {
                        Some(info.clone())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            table.modes[id.0].variant = Some(crate::modes::VariantMode {
                items: variant_items,
                occurrences,
                tag_fields,
            });
            Type::Struct(id)
        }
        crate::ast::ModeDefinitionBody::Set(elements) => {
            let mut names = HashSet::new();
            let mut values = HashSet::new();
            let mut infos = Vec::with_capacity(elements.len());
            for (index, element) in elements.iter().enumerate() {
                if !names.insert(element.name.clone()) {
                    return Err(Error::new(
                        element.span,
                        format!("duplicate set element `{}`", element.name),
                    ));
                }
                let value = element.value.unwrap_or(index as i128);
                if !values.insert(value) {
                    return Err(Error::new(
                        element.span,
                        format!("duplicate set representation value `{value}`"),
                    ));
                }
                infos.push((element.name.clone(), value));
            }
            let id = crate::types::SetId(table.sets.len());
            table.sets.push(crate::modes::SetMode {
                name: mode_def.name.clone(),
                path: mode_path.clone(),
                package: top_package,
                module: top,
                package_name: top_package_name.clone(),
                module_name: module_name.clone(),
                elements: infos,
            });
            Type::Set(id)
        }
        crate::ast::ModeDefinitionBody::Moreta {
            kind,
            spec,
            abstract_attr,
            final_attr,
            assignable,
            bases,
            implements,
            spec_components,
            declarations,
            invariant,
            ..
        } => {
            let mut base_ids = Vec::new();
            let mut inherited_private = HashSet::new();
            let mut interface_ids = Vec::new();
            let mut required_interfaces: Vec<(String, crate::types::MoretaId)> = Vec::new();
            let mut components: Vec<crate::modes::MoretaComponent> = Vec::new();
            for base in bases {
                let base_ref = ModeRef {
                    name: base.clone(),
                    arrays: Vec::new(),
                    string_length: None,
                    varying: false,
                    access: false,
                    range: None,
                    access_dynamic: false,
                    powerset: false,
                    reference: false,
                    row: false,
                    element_reference: false,
                    element_row: false,
                    buffer_element: None,
                    access_indexed: false,
                    access_index: None,
                    span: mode_def.span,
                };
                let Type::Moreta(base_id) = resolve_mode_with(&base_ref, resolution)? else {
                    return Err(Error::new(
                        mode_def.span,
                        format!("module mode base `{base}` is not a module mode"),
                    ));
                };
                if table.moretas[base_id.0].final_mode {
                    return Err(Error::new(
                        mode_def.span,
                        format!("cannot derive from final mode `{base}`"),
                    ));
                }
                let base_is_interface =
                    table.moretas[base_id.0].kind == crate::ast::MoretaKind::Interface;
                if base_is_interface {
                    interface_ids.push(base_id);
                    if *kind != crate::ast::MoretaKind::Interface {
                        required_interfaces.push((base.clone(), base_id));
                    } else {
                        for component in &table.moretas[base_id.0].components {
                            if is_lifecycle_component(component) {
                                continue;
                            }
                            if !components
                                .iter()
                                .any(|existing| existing.name() == component.name())
                            {
                                if component.visibility() == ComponentVisibility::Private {
                                    inherited_private.insert(component.name().to_owned());
                                }
                                components.push(component.clone());
                            }
                        }
                    }
                } else {
                    base_ids.push(base_id);
                    for component in &table.moretas[base_id.0].components {
                        if is_lifecycle_component(component) {
                            continue;
                        }
                        if !components
                            .iter()
                            .any(|existing| existing.name() == component.name())
                        {
                            if component.visibility() == ComponentVisibility::Private {
                                inherited_private.insert(component.name().to_owned());
                            }
                            components.push(component.clone());
                        }
                    }
                }
            }
            // Nested mode components inherited from a base mode remain addressable
            // through the derived mode's qualified path.
            let derived_prefix = mode_path.as_deref().unwrap_or(&mode_def.name);
            let inherited_mode_aliases: Vec<(String, Type, ComponentVisibility)> = components
                .iter()
                .filter_map(|component| {
                    let crate::modes::MoretaComponent::Mode {
                        name,
                        ty,
                        visibility,
                    } = component
                    else {
                        return None;
                    };
                    let leaf = name.rsplit('!').next().unwrap_or(name);
                    let alias = format!("{derived_prefix}!{leaf}");
                    (alias != *name).then_some((alias, *ty, *visibility))
                })
                .collect();
            for (alias, ty, visibility) in inherited_mode_aliases {
                if !components.iter().any(|component| component.name() == alias) {
                    if visibility == ComponentVisibility::Private {
                        inherited_private.insert(alias.clone());
                    }
                    components.push(crate::modes::MoretaComponent::Mode {
                        name: alias,
                        ty,
                        visibility,
                    });
                }
            }
            for interface in implements {
                let interface_ref = ModeRef {
                    name: interface.clone(),
                    arrays: Vec::new(),
                    string_length: None,
                    varying: false,
                    access: false,
                    range: None,
                    access_dynamic: false,
                    powerset: false,
                    reference: false,
                    row: false,
                    element_reference: false,
                    element_row: false,
                    buffer_element: None,
                    access_indexed: false,
                    access_index: None,
                    span: mode_def.span,
                };
                let Type::Moreta(interface_id) = resolve_mode_with(&interface_ref, resolution)?
                else {
                    return Err(Error::new(
                        mode_def.span,
                        format!("implemented mode `{interface}` is not a moreta mode"),
                    ));
                };
                if table.moretas[interface_id.0].kind != crate::ast::MoretaKind::Interface {
                    return Err(Error::new(
                        mode_def.span,
                        format!("`{interface}` is not an interface mode"),
                    ));
                }
                interface_ids.push(interface_id);
                required_interfaces.push((interface.clone(), interface_id));
            }
            let mut public_names = HashSet::new();
            for declaration in declarations {
                if let Declaration::Visibility(visibility) = declaration {
                    if visibility.kind == crate::ast::VisibilityKind::Grant {
                        for name in &visibility.names {
                            public_names.insert(name.name.clone());
                        }
                    }
                }
            }
            let mut spec_components: HashSet<String> = spec_components.iter().cloned().collect();
            if *spec {
                spec_components.extend(declarations.iter().filter_map(declaration_component_name));
            }
            let is_interface = *kind == crate::ast::MoretaKind::Interface;
            let visibility_for = |name: &str| {
                if is_interface || (public_names.contains(name) && spec_components.contains(name)) {
                    ComponentVisibility::Public
                } else if spec_components.contains(name) {
                    ComponentVisibility::Internal
                } else {
                    ComponentVisibility::Private
                }
            };
            let mut seen = HashSet::new();
            for declaration in declarations {
                match declaration {
                    Declaration::Synonym(_) => {}
                    Declaration::Var(vars) => {
                        for var in vars {
                            let ty = resolve_mode_with(&var.mode, resolution)?;
                            if !seen.insert(var.name.clone()) {
                                return Err(Error::new(
                                    var.span,
                                    format!("duplicate component `{}`", var.name),
                                ));
                            }
                            components.retain(|component| component.name() != var.name);
                            inherited_private.remove(&var.name);
                            components.push(crate::modes::MoretaComponent::Var {
                                name: var.name.clone(),
                                ty,
                                visibility: visibility_for(&var.name),
                            });
                        }
                    }
                    Declaration::Proc(proc_def) => {
                        let signature = signature_from_params_with(
                            &proc_def.params,
                            &proc_def.result,
                            &proc_def.exceptions,
                            resolution,
                        )?;
                        if !seen.insert(proc_def.name.clone()) {
                            return Err(Error::new(
                                proc_def.span,
                                format!("duplicate component `{}`", proc_def.name),
                            ));
                        }
                        components.retain(|component| component.name() != proc_def.name);
                        inherited_private.remove(&proc_def.name);
                        components.push(crate::modes::MoretaComponent::Proc {
                            name: proc_def.name.clone(),
                            signature,
                            span: proc_def.span,
                            constructor: proc_def.constructor,
                            destructor: proc_def.destructor,
                            visibility: visibility_for(&proc_def.name),
                            implemented: true,
                            reimplement: proc_def.reimplement,
                            final_proc: proc_def.final_proc,
                            incomplete: proc_def.incomplete,
                            assertions: proc_def.pre.is_some() || proc_def.post.is_some(),
                        });
                    }
                    Declaration::ProcSignature(signature) => {
                        let ty = signature_from_params_with(
                            &signature.params,
                            &signature.result,
                            &signature.exceptions,
                            resolution,
                        )?;
                        if !seen.insert(signature.name.clone()) {
                            return Err(Error::new(
                                signature.span,
                                format!("duplicate component `{}`", signature.name),
                            ));
                        }
                        components.retain(|component| component.name() != signature.name);
                        inherited_private.remove(&signature.name);
                        components.push(crate::modes::MoretaComponent::Proc {
                            name: signature.name.clone(),
                            signature: ty,
                            span: signature.span,
                            constructor: signature.constructor,
                            destructor: signature.destructor,
                            visibility: visibility_for(&signature.name),
                            implemented: false,
                            reimplement: signature.reimplement,
                            final_proc: signature.final_proc,
                            incomplete: signature.incomplete,
                            assertions: false,
                        });
                    }
                    Declaration::Visibility(_) => {}
                    Declaration::Mode(nested) => {
                        let parent_path = mode_path.as_deref().unwrap_or(&mode_def.name);
                        let nested_path = Some(format!("{parent_path}!{}", nested.name));
                        let ty = build_mode_definition(
                            nested,
                            top,
                            top_package,
                            top_package_name.clone(),
                            module_name.clone(),
                            nested_path,
                            resolution,
                            predeclared,
                            table,
                            moreta_sources,
                        )?;
                        for (prefix, ty) in [
                            (nested.name.clone(), ty),
                            (format!("{}!{}", parent_path, nested.name), ty),
                        ] {
                            components.retain(|component| component.name() != prefix);
                            inherited_private.remove(&prefix);
                            components.push(crate::modes::MoretaComponent::Mode {
                                name: prefix.clone(),
                                ty,
                                visibility: visibility_for(&nested.name),
                            });
                            resolution.insert(prefix, ty);
                        }
                    }
                    _ => {
                        return Err(Error::new(
                            mode_def.span,
                            "unsupported module mode component",
                        ));
                    }
                }
            }
            let constructors: Vec<_> = components
                .iter()
                .filter(|component| {
                    matches!(
                        component,
                        crate::modes::MoretaComponent::Proc {
                            constructor: true,
                            ..
                        }
                    )
                })
                .collect();
            let destructors: Vec<_> = components
                .iter()
                .filter(|component| {
                    matches!(
                        component,
                        crate::modes::MoretaComponent::Proc {
                            destructor: true,
                            ..
                        }
                    )
                })
                .collect();
            if constructors.len() > 1 {
                return Err(Error::new(
                    mode_def.span,
                    "a module mode may have at most one constructor",
                ));
            }
            if destructors.len() > 1 {
                return Err(Error::new(
                    mode_def.span,
                    "a module mode may have at most one destructor",
                ));
            }
            if let Some(crate::modes::MoretaComponent::Proc {
                signature, span, ..
            }) = constructors.first()
            {
                if signature.result.is_some() {
                    return Err(Error::new(*span, "a constructor cannot return a value"));
                }
            }
            if let Some(crate::modes::MoretaComponent::Proc {
                signature, span, ..
            }) = destructors.first()
            {
                if signature.result.is_some() || !signature.params.is_empty() {
                    return Err(Error::new(
                        *span,
                        "a destructor cannot take parameters or return a value",
                    ));
                }
            }
            if *kind == crate::ast::MoretaKind::Task {
                for component in &components {
                    if let crate::modes::MoretaComponent::Proc {
                        name, signature, ..
                    } = component
                    {
                        if signature.result.is_some() {
                            return Err(Error::new(
                                mode_def.span,
                                format!(
                                    "task component procedure `{name}` must not return a value"
                                ),
                            ));
                        }
                        if signature
                            .passing
                            .iter()
                            .any(|passing| *passing != crate::ast::Passing::In)
                        {
                            return Err(Error::new(
                                mode_def.span,
                                format!(
                                    "task component procedure `{name}` must use only IN parameters"
                                ),
                            ));
                        }
                    }
                }
            }
            let declared_proc_names: HashSet<String> = declarations
                .iter()
                .filter_map(|declaration| match declaration {
                    Declaration::Proc(proc_def) => Some(proc_def.name.clone()),
                    Declaration::ProcSignature(signature) => Some(signature.name.clone()),
                    _ => None,
                })
                .collect();
            if is_interface && !implements.is_empty() {
                return Err(Error::new(
                    mode_def.span,
                    "an interface mode cannot use IMPLEMENTS",
                ));
            }
            let immediate_bases: Vec<types::MoretaId> = base_ids
                .iter()
                .chain(interface_ids.iter())
                .copied()
                .collect();
            for component in &components {
                let crate::modes::MoretaComponent::Proc {
                    name,
                    signature,
                    constructor,
                    destructor,
                    visibility,
                    implemented,
                    reimplement,
                    final_proc,
                    incomplete,
                    assertions,
                    ..
                } = component
                else {
                    continue;
                };
                if is_interface {
                    if *constructor || *destructor {
                        return Err(Error::new(
                            mode_def.span,
                            format!(
                                "interface mode `{}` cannot declare constructor or destructor `{name}`",
                                mode_def.name
                            ),
                        ));
                    }
                    if !*incomplete {
                        return Err(Error::new(
                            mode_def.span,
                            format!(
                                "interface procedure component `{name}` must specify INCOMPLETE"
                            ),
                        ));
                    }
                    if *reimplement {
                        return Err(Error::new(
                            mode_def.span,
                            format!(
                                "interface procedure component `{name}` must not specify REIMPLEMENT"
                            ),
                        ));
                    }
                }
                if *incomplete && *implemented {
                    return Err(Error::new(
                        mode_def.span,
                        format!(
                            "incomplete procedure component `{name}` must not have a body definition"
                        ),
                    ));
                }
                if *incomplete && *visibility != ComponentVisibility::Public {
                    return Err(Error::new(
                        mode_def.span,
                        format!("INCOMPLETE procedure component `{name}` must be public"),
                    ));
                }
                if *final_proc && *visibility == ComponentVisibility::Private {
                    return Err(Error::new(
                        mode_def.span,
                        format!("FINAL procedure component `{name}` must not be private"),
                    ));
                }
                if *assertions && *visibility != ComponentVisibility::Public {
                    return Err(Error::new(
                        mode_def.span,
                        format!(
                            "procedure component `{name}` with PRE/POST assertions must be public"
                        ),
                    ));
                }
                if *reimplement {
                    if *visibility != ComponentVisibility::Public {
                        return Err(Error::new(
                            mode_def.span,
                            format!("REIMPLEMENT procedure component `{name}` must be public"),
                        ));
                    }
                    if *constructor || *destructor {
                        return Err(Error::new(
                            mode_def.span,
                            format!(
                                "constructor or destructor `{name}` must not specify REIMPLEMENT"
                            ),
                        ));
                    }
                    let base_match = immediate_bases.iter().find_map(|base| {
                        let candidate = table.moreta_component_inherited(*base, name)?;
                        match candidate {
                            crate::modes::MoretaComponent::Proc {
                                signature: candidate_signature,
                                constructor: false,
                                destructor: false,
                                visibility: ComponentVisibility::Public,
                                final_proc,
                                ..
                            } if candidate_signature == signature => Some((*base, *final_proc)),
                            _ => None,
                        }
                    });
                    let Some((_base, base_final)) = base_match else {
                        return Err(Error::new(
                            mode_def.span,
                            format!(
                                "REIMPLEMENT procedure `{name}` in mode `{}` requires a matching public base procedure",
                                mode_def.name
                            ),
                        ));
                    };
                    if base_final {
                        return Err(Error::new(
                            mode_def.span,
                            format!(
                                "cannot reimplement FINAL procedure `{name}` in mode `{}`",
                                mode_def.name
                            ),
                        ));
                    }
                } else if declared_proc_names.contains(name) {
                    for base in &immediate_bases {
                        if let Some(crate::modes::MoretaComponent::Proc {
                            final_proc: true,
                            visibility: ComponentVisibility::Public,
                            ..
                        }) = table.moreta_component_inherited(*base, name)
                        {
                            return Err(Error::new(
                                mode_def.span,
                                format!(
                                    "cannot override FINAL procedure `{name}` in mode `{}`",
                                    mode_def.name
                                ),
                            ));
                        }
                    }
                }
            }
            let has_incomplete = components.iter().any(|component| {
                matches!(
                    component,
                    crate::modes::MoretaComponent::Proc {
                        incomplete: true,
                        ..
                    }
                )
            });
            if has_incomplete && !*abstract_attr && !is_interface {
                return Err(Error::new(
                    mode_def.span,
                    format!(
                        "module mode `{}` with incomplete components must specify ABSTRACT",
                        mode_def.name
                    ),
                ));
            }
            if has_incomplete && *final_attr {
                return Err(Error::new(
                    mode_def.span,
                    format!(
                        "FINAL mode `{}` must not contain incomplete components",
                        mode_def.name
                    ),
                ));
            }
            if *abstract_attr && *assignable {
                return Err(Error::new(
                    mode_def.span,
                    format!(
                        "mode `{}` cannot be both ABSTRACT and ASSIGNABLE",
                        mode_def.name
                    ),
                ));
            }
            for (interface_name, interface_id) in &required_interfaces {
                for component in &table.moretas[interface_id.0].components {
                    let ok = match component {
                        crate::modes::MoretaComponent::Var { name, ty, .. } => {
                            components.iter().any(|candidate| {
                                matches!(
                                    candidate,
                                    crate::modes::MoretaComponent::Var {
                                        name: candidate_name,
                                        ty: candidate_ty,
                                        visibility,
                                    } if candidate_name == name
                                        && candidate_ty == ty
                                        && *visibility == ComponentVisibility::Public
                                )
                            })
                        }
                        crate::modes::MoretaComponent::Proc {
                            name, signature, ..
                        } => components.iter().any(|candidate| {
                            matches!(
                                candidate,
                                crate::modes::MoretaComponent::Proc {
                                    name: candidate_name,
                                    signature: candidate_signature,
                                    constructor: false,
                                    destructor: false,
                                    implemented,
                                    incomplete,
                                    visibility,
                                    ..
                                } if candidate_name == name
                                    && candidate_signature == signature
                                    && (*implemented || *incomplete)
                                    && *visibility == ComponentVisibility::Public
                            )
                        }),
                        crate::modes::MoretaComponent::Mode { name, ty, .. } => {
                            components.iter().any(|candidate| {
                                matches!(
                                    candidate,
                                    crate::modes::MoretaComponent::Mode {
                                        name: candidate_name,
                                        ty: candidate_ty,
                                        visibility,
                                    } if candidate_name.rsplit('!').next()
                                        == name.rsplit('!').next()
                                        && structurally_equivalent(*candidate_ty, *ty, table)
                                        && *visibility == ComponentVisibility::Public
                                )
                            })
                        }
                    };
                    if !ok {
                        return Err(Error::new(
                            mode_def.span,
                            format!(
                                "mode `{}` does not implement component `{}` of interface `{interface_name}`",
                                mode_def.name,
                                component.name()
                            ),
                        ));
                    }
                }
            }
            let id = crate::types::MoretaId(table.moretas.len());
            moreta_sources.insert(
                id,
                MoretaSource {
                    declarations: declarations.clone(),
                    invariant: invariant.clone(),
                },
            );
            table.moretas.push(crate::modes::MoretaMode {
                name: mode_def.name.clone(),
                path: mode_path.clone(),
                kind: *kind,
                package: top_package,
                module: top,
                package_name: top_package_name.clone(),
                module_name: module_name.clone(),
                bases: base_ids,
                implements: interface_ids,
                abstract_mode: *spec
                    || *abstract_attr
                    || *kind == crate::ast::MoretaKind::Interface,
                final_mode: *final_attr,
                assignable: *assignable && *kind == crate::ast::MoretaKind::Module,
                components,
                inherited_private,
            });
            Type::Moreta(id)
        }
        crate::ast::ModeDefinitionBody::Alias(mode) => resolve_mode_with(mode, resolution)?,
        crate::ast::ModeDefinitionBody::Generic { .. }
        | crate::ast::ModeDefinitionBody::GenericInstance { .. } => {
            return Err(Error::new(
                mode_def.span,
                "internal: generic mode was not expanded",
            ));
        }
    };
    Ok(ty)
}

pub(crate) fn resolve_mode_with(
    mode: &ModeRef,
    mode_names: &HashMap<String, Type>,
) -> Result<Type, Error> {
    types::resolve_mode_ref(mode, mode_names).ok_or_else(|| {
        if mode.powerset {
            Error::new(
                mode.span,
                "POWERSET member mode must be a scalar mode",
            )
        } else if mode.access {
            Error::new(mode.span, "ACCESS record mode is not supported")
        } else {
            Error::new(
                mode.span,
                format!(
                    "unknown mode `{}`; array elements must be scalar modes or the mode must be previously defined",
                    mode.name
                ),
            )
        }
    })
}

fn structurally_equivalent(left: Type, right: Type, table: &crate::modes::ModeTable) -> bool {
    if left == right {
        return true;
    }
    match (left, right) {
        (Type::Struct(left_id), Type::Struct(right_id)) => {
            let left_mode = table.get(left_id);
            let right_mode = table.get(right_id);
            if left_mode.variant.is_some() || right_mode.variant.is_some() {
                return false;
            }
            let left_fields = &left_mode.fields;
            let right_fields = &right_mode.fields;
            left_fields.len() == right_fields.len()
                && left_fields.iter().zip(right_fields).all(|(left, right)| {
                    left.name == right.name && structurally_equivalent(left.ty, right.ty, table)
                })
        }
        (Type::Set(left_id), Type::Set(right_id)) => {
            let mut left_elements = table.get_set(left_id).elements.clone();
            let mut right_elements = table.get_set(right_id).elements.clone();
            left_elements.sort_by_key(|(_, value)| *value);
            right_elements.sort_by_key(|(_, value)| *value);
            left_elements.len() == right_elements.len()
                && left_elements
                    .iter()
                    .zip(&right_elements)
                    .all(|(left, right)| left.1 == right.1)
        }
        (Type::Array(left), Type::Array(right)) => {
            left.low == right.low
                && left.high == right.high
                && structurally_equivalent(left.element.ty(), right.element.ty(), table)
        }
        (Type::MultiArray(left), Type::MultiArray(right)) => {
            left.dimensions() == right.dimensions()
                && structurally_equivalent(left.element.ty(), right.element.ty(), table)
        }
        (Type::Ref(left), Type::Ref(right)) => {
            ref_targets_structurally_equivalent(left, right, table)
        }
        (Type::Row(left), Type::Row(right)) => {
            ref_targets_structurally_equivalent(left, right, table)
        }
        _ => false,
    }
}

fn ref_targets_structurally_equivalent(
    left: types::RefTarget,
    right: types::RefTarget,
    table: &crate::modes::ModeTable,
) -> bool {
    if left == right {
        return true;
    }
    match (left, right) {
        (types::RefTarget::Struct(left), types::RefTarget::Struct(right)) => {
            structurally_equivalent(Type::Struct(left), Type::Struct(right), table)
        }
        (types::RefTarget::Set(left), types::RefTarget::Set(right)) => {
            structurally_equivalent(Type::Set(left), Type::Set(right), table)
        }
        (types::RefTarget::Array(left), types::RefTarget::Array(right)) => {
            left.low == right.low
                && left.high == right.high
                && structurally_equivalent(left.element.ty(), right.element.ty(), table)
        }
        (types::RefTarget::MultiArray(left), types::RefTarget::MultiArray(right)) => {
            left.dimensions() == right.dimensions()
                && structurally_equivalent(left.element.ty(), right.element.ty(), table)
        }
        _ => false,
    }
}

pub fn collect_interface(
    module: &Module,
    mode_names: &HashMap<String, Type>,
) -> Result<ModuleInterface, Error> {
    let mut interface = ModuleInterface {
        modes: mode_names.clone(),
        ..ModuleInterface::default()
    };

    // A mode brought in by `SEIZE` is not known while interfaces are collected;
    // the mode checker resolves those names later. Only those specific names may be
    // skipped here, so genuine typos still fail.
    let seized: HashSet<&str> = module
        .declarations
        .iter()
        .filter_map(|declaration| match declaration {
            Declaration::Visibility(visibility) if visibility.kind == VisibilityKind::Seize => {
                Some(visibility)
            }
            _ => None,
        })
        .flat_map(|visibility| visibility.names.iter())
        .map(|name| name.name.as_str())
        .collect();

    for declaration in &module.declarations {
        match declaration {
            Declaration::Process(_)
            | Declaration::Signal(_)
            | Declaration::GenericProcess(_)
            | Declaration::GenericProcessInstance(_)
            | Declaration::Synonym(_) => {}
            Declaration::Var(list) => {
                for var in list {
                    let ty = match resolve_mode_with(&var.mode, mode_names) {
                        Ok(ty) => ty,
                        Err(_) if seized.contains(var.mode.name.as_str()) => continue,
                        Err(error) => return Err(error),
                    };
                    if interface.vars.insert(var.name.clone(), ty).is_some()
                        || interface.procs.contains_key(&var.name)
                    {
                        return Err(Error::new(
                            var.span,
                            format!("duplicate declaration of `{}`", var.name),
                        ));
                    }
                }
            }
            Declaration::Proc(proc_def) => {
                let signature = match signature_from_params_with(
                    &proc_def.params,
                    &proc_def.result,
                    &proc_def.exceptions,
                    mode_names,
                ) {
                    Ok(signature) => signature,
                    Err(_) if has_seized_mode(&proc_def.params, &proc_def.result, &seized) => {
                        continue
                    }
                    Err(error) => return Err(error),
                };
                if interface
                    .procs
                    .insert(proc_def.name.clone(), signature)
                    .is_some()
                    || interface.vars.contains_key(&proc_def.name)
                {
                    return Err(Error::new(
                        proc_def.span,
                        format!("duplicate declaration of `{}`", proc_def.name),
                    ));
                }
            }
            Declaration::ProcSignature(signature) => {
                let proc_sig = match signature_from_params_with(
                    &signature.params,
                    &signature.result,
                    &signature.exceptions,
                    mode_names,
                ) {
                    Ok(proc_sig) => proc_sig,
                    Err(_) if has_seized_mode(&signature.params, &signature.result, &seized) => {
                        continue
                    }
                    Err(error) => return Err(error),
                };
                if interface
                    .procs
                    .insert(signature.name.clone(), proc_sig)
                    .is_some()
                    || interface.vars.contains_key(&signature.name)
                {
                    return Err(Error::new(
                        signature.span,
                        format!("duplicate declaration of `{}`", signature.name),
                    ));
                }
            }
            Declaration::Mode(_)
            | Declaration::Visibility(_)
            | Declaration::SpecModule(_)
            | Declaration::GenericProc(_)
            | Declaration::GenericProcInstance(_) => {}
        }
    }

    Ok(interface)
}

fn has_seized_mode(params: &[Param], result: &Option<ModeRef>, seized: &HashSet<&str>) -> bool {
    params
        .iter()
        .any(|param| seized.contains(param.mode.name.as_str()))
        || result
            .as_ref()
            .is_some_and(|mode| seized.contains(mode.name.as_str()))
}

pub fn signature_from_params(
    params: &[Param],
    result: &Option<ModeRef>,
    exceptions: &[String],
) -> Result<ProcType, Error> {
    signature_from_params_with(params, result, exceptions, &HashMap::new())
}

pub fn signature_from_params_with(
    params: &[Param],
    result: &Option<ModeRef>,
    exceptions: &[String],
    mode_names: &HashMap<String, Type>,
) -> Result<ProcType, Error> {
    let mut param_types = Vec::with_capacity(params.len());
    let mut passing = Vec::with_capacity(params.len());
    let mut seen = HashSet::new();

    for param in params {
        passing.push(param.passing);
        if !seen.insert(param.name.as_str()) {
            return Err(Error::new(
                param.span,
                format!("duplicate parameter `{}`", param.name),
            ));
        }
        param_types.push(resolve_mode_with(&param.mode, mode_names)?);
    }

    let result_type = match result {
        Some(mode) => Some(resolve_mode_with(mode, mode_names)?),
        None => None,
    };

    Ok(ProcType {
        params: param_types,
        passing,
        result: result_type,
        exceptions: Some(exceptions.to_vec()),
    })
}

fn is_lifecycle_component(component: &crate::modes::MoretaComponent) -> bool {
    matches!(
        component,
        crate::modes::MoretaComponent::Proc {
            constructor: true,
            ..
        } | crate::modes::MoretaComponent::Proc {
            destructor: true,
            ..
        }
    )
}

fn declaration_component_name(declaration: &Declaration) -> Option<String> {
    match declaration {
        Declaration::Var(vars) => vars.first().map(|var| var.name.clone()),
        Declaration::Proc(proc_def) => Some(proc_def.name.clone()),
        Declaration::ProcSignature(signature) => Some(signature.name.clone()),
        Declaration::Mode(mode_def) => Some(mode_def.name.clone()),
        _ => None,
    }
}

pub fn resolve_mode(mode: &ModeRef) -> Result<Type, Error> {
    types::resolve_mode(&mode.name).ok_or_else(|| {
        Error::new(
            mode.span,
            format!(
                "unknown mode `{}`; v0 supports SHORT_INT, INT, LONG_INT, BOOL, CHAR, and CHARS",
                mode.name
            ),
        )
    })
}
