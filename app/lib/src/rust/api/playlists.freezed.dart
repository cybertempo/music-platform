// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'playlists.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$QueuePointDto {

 BigInt get field0;
/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$QueuePointDtoCopyWith<QueuePointDto> get copyWith => _$QueuePointDtoCopyWithImpl<QueuePointDto>(this as QueuePointDto, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as QueuePointDto;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is QueuePointDto&&(identical(other.field0, _this.field0) || other.field0 == _this.field0));
}


@override
int get hashCode {
  final _this = this as QueuePointDto;
  return Object.hash(runtimeType,_this.field0);
}

@override
String toString() {
  final _this = this as QueuePointDto;
  return 'QueuePointDto(field0: ${_this.field0})';
}


}

/// @nodoc
abstract mixin class $QueuePointDtoCopyWith<$Res>  {
  factory $QueuePointDtoCopyWith(QueuePointDto value, $Res Function(QueuePointDto) _then) = _$QueuePointDtoCopyWithImpl;
@useResult
$Res call({
 BigInt field0
});




}
/// @nodoc
class _$QueuePointDtoCopyWithImpl<$Res>
    implements $QueuePointDtoCopyWith<$Res> {
  _$QueuePointDtoCopyWithImpl(this._self, this._then);

  final QueuePointDto _self;
  final $Res Function(QueuePointDto) _then;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? field0 = null,}) {
  return _then(_self.copyWith(
field0: null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}

}


/// Adds pattern-matching-related methods to [QueuePointDto].
extension QueuePointDtoPatterns on QueuePointDto {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( QueuePointDto_StopAfter value)?  stopAfter,TResult Function( QueuePointDto_LoopTo value)?  loopTo,TResult Function( QueuePointDto_StopAfterGroup value)?  stopAfterGroup,TResult Function( QueuePointDto_LoopGroup value)?  loopGroup,required TResult orElse(),}){
final _that = this;
switch (_that) {
case QueuePointDto_StopAfter() when stopAfter != null:
return stopAfter(_that);case QueuePointDto_LoopTo() when loopTo != null:
return loopTo(_that);case QueuePointDto_StopAfterGroup() when stopAfterGroup != null:
return stopAfterGroup(_that);case QueuePointDto_LoopGroup() when loopGroup != null:
return loopGroup(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( QueuePointDto_StopAfter value)  stopAfter,required TResult Function( QueuePointDto_LoopTo value)  loopTo,required TResult Function( QueuePointDto_StopAfterGroup value)  stopAfterGroup,required TResult Function( QueuePointDto_LoopGroup value)  loopGroup,}){
final _that = this;
switch (_that) {
case QueuePointDto_StopAfter():
return stopAfter(_that);case QueuePointDto_LoopTo():
return loopTo(_that);case QueuePointDto_StopAfterGroup():
return stopAfterGroup(_that);case QueuePointDto_LoopGroup():
return loopGroup(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( QueuePointDto_StopAfter value)?  stopAfter,TResult? Function( QueuePointDto_LoopTo value)?  loopTo,TResult? Function( QueuePointDto_StopAfterGroup value)?  stopAfterGroup,TResult? Function( QueuePointDto_LoopGroup value)?  loopGroup,}){
final _that = this;
switch (_that) {
case QueuePointDto_StopAfter() when stopAfter != null:
return stopAfter(_that);case QueuePointDto_LoopTo() when loopTo != null:
return loopTo(_that);case QueuePointDto_StopAfterGroup() when stopAfterGroup != null:
return stopAfterGroup(_that);case QueuePointDto_LoopGroup() when loopGroup != null:
return loopGroup(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( BigInt field0)?  stopAfter,TResult Function( BigInt field0)?  loopTo,TResult Function( BigInt field0)?  stopAfterGroup,TResult Function( BigInt field0)?  loopGroup,required TResult orElse(),}) {final _that = this;
switch (_that) {
case QueuePointDto_StopAfter() when stopAfter != null:
return stopAfter(_that.field0);case QueuePointDto_LoopTo() when loopTo != null:
return loopTo(_that.field0);case QueuePointDto_StopAfterGroup() when stopAfterGroup != null:
return stopAfterGroup(_that.field0);case QueuePointDto_LoopGroup() when loopGroup != null:
return loopGroup(_that.field0);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( BigInt field0)  stopAfter,required TResult Function( BigInt field0)  loopTo,required TResult Function( BigInt field0)  stopAfterGroup,required TResult Function( BigInt field0)  loopGroup,}) {final _that = this;
switch (_that) {
case QueuePointDto_StopAfter():
return stopAfter(_that.field0);case QueuePointDto_LoopTo():
return loopTo(_that.field0);case QueuePointDto_StopAfterGroup():
return stopAfterGroup(_that.field0);case QueuePointDto_LoopGroup():
return loopGroup(_that.field0);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( BigInt field0)?  stopAfter,TResult? Function( BigInt field0)?  loopTo,TResult? Function( BigInt field0)?  stopAfterGroup,TResult? Function( BigInt field0)?  loopGroup,}) {final _that = this;
switch (_that) {
case QueuePointDto_StopAfter() when stopAfter != null:
return stopAfter(_that.field0);case QueuePointDto_LoopTo() when loopTo != null:
return loopTo(_that.field0);case QueuePointDto_StopAfterGroup() when stopAfterGroup != null:
return stopAfterGroup(_that.field0);case QueuePointDto_LoopGroup() when loopGroup != null:
return loopGroup(_that.field0);case _:
  return null;

}
}

}

/// @nodoc


class QueuePointDto_StopAfter extends QueuePointDto {
  const QueuePointDto_StopAfter(this.field0): super._();
  

@override final  BigInt field0;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$QueuePointDto_StopAfterCopyWith<QueuePointDto_StopAfter> get copyWith => _$QueuePointDto_StopAfterCopyWithImpl<QueuePointDto_StopAfter>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is QueuePointDto_StopAfter&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'QueuePointDto.stopAfter(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $QueuePointDto_StopAfterCopyWith<$Res> implements $QueuePointDtoCopyWith<$Res> {
  factory $QueuePointDto_StopAfterCopyWith(QueuePointDto_StopAfter value, $Res Function(QueuePointDto_StopAfter) _then) = _$QueuePointDto_StopAfterCopyWithImpl;
@override @useResult
$Res call({
 BigInt field0
});




}
/// @nodoc
class _$QueuePointDto_StopAfterCopyWithImpl<$Res>
    implements $QueuePointDto_StopAfterCopyWith<$Res> {
  _$QueuePointDto_StopAfterCopyWithImpl(this._self, this._then);

  final QueuePointDto_StopAfter _self;
  final $Res Function(QueuePointDto_StopAfter) _then;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(QueuePointDto_StopAfter(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class QueuePointDto_LoopTo extends QueuePointDto {
  const QueuePointDto_LoopTo(this.field0): super._();
  

@override final  BigInt field0;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$QueuePointDto_LoopToCopyWith<QueuePointDto_LoopTo> get copyWith => _$QueuePointDto_LoopToCopyWithImpl<QueuePointDto_LoopTo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is QueuePointDto_LoopTo&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'QueuePointDto.loopTo(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $QueuePointDto_LoopToCopyWith<$Res> implements $QueuePointDtoCopyWith<$Res> {
  factory $QueuePointDto_LoopToCopyWith(QueuePointDto_LoopTo value, $Res Function(QueuePointDto_LoopTo) _then) = _$QueuePointDto_LoopToCopyWithImpl;
@override @useResult
$Res call({
 BigInt field0
});




}
/// @nodoc
class _$QueuePointDto_LoopToCopyWithImpl<$Res>
    implements $QueuePointDto_LoopToCopyWith<$Res> {
  _$QueuePointDto_LoopToCopyWithImpl(this._self, this._then);

  final QueuePointDto_LoopTo _self;
  final $Res Function(QueuePointDto_LoopTo) _then;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(QueuePointDto_LoopTo(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class QueuePointDto_StopAfterGroup extends QueuePointDto {
  const QueuePointDto_StopAfterGroup(this.field0): super._();
  

@override final  BigInt field0;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$QueuePointDto_StopAfterGroupCopyWith<QueuePointDto_StopAfterGroup> get copyWith => _$QueuePointDto_StopAfterGroupCopyWithImpl<QueuePointDto_StopAfterGroup>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is QueuePointDto_StopAfterGroup&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'QueuePointDto.stopAfterGroup(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $QueuePointDto_StopAfterGroupCopyWith<$Res> implements $QueuePointDtoCopyWith<$Res> {
  factory $QueuePointDto_StopAfterGroupCopyWith(QueuePointDto_StopAfterGroup value, $Res Function(QueuePointDto_StopAfterGroup) _then) = _$QueuePointDto_StopAfterGroupCopyWithImpl;
@override @useResult
$Res call({
 BigInt field0
});




}
/// @nodoc
class _$QueuePointDto_StopAfterGroupCopyWithImpl<$Res>
    implements $QueuePointDto_StopAfterGroupCopyWith<$Res> {
  _$QueuePointDto_StopAfterGroupCopyWithImpl(this._self, this._then);

  final QueuePointDto_StopAfterGroup _self;
  final $Res Function(QueuePointDto_StopAfterGroup) _then;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(QueuePointDto_StopAfterGroup(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class QueuePointDto_LoopGroup extends QueuePointDto {
  const QueuePointDto_LoopGroup(this.field0): super._();
  

@override final  BigInt field0;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$QueuePointDto_LoopGroupCopyWith<QueuePointDto_LoopGroup> get copyWith => _$QueuePointDto_LoopGroupCopyWithImpl<QueuePointDto_LoopGroup>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is QueuePointDto_LoopGroup&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'QueuePointDto.loopGroup(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $QueuePointDto_LoopGroupCopyWith<$Res> implements $QueuePointDtoCopyWith<$Res> {
  factory $QueuePointDto_LoopGroupCopyWith(QueuePointDto_LoopGroup value, $Res Function(QueuePointDto_LoopGroup) _then) = _$QueuePointDto_LoopGroupCopyWithImpl;
@override @useResult
$Res call({
 BigInt field0
});




}
/// @nodoc
class _$QueuePointDto_LoopGroupCopyWithImpl<$Res>
    implements $QueuePointDto_LoopGroupCopyWith<$Res> {
  _$QueuePointDto_LoopGroupCopyWithImpl(this._self, this._then);

  final QueuePointDto_LoopGroup _self;
  final $Res Function(QueuePointDto_LoopGroup) _then;

/// Create a copy of QueuePointDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(QueuePointDto_LoopGroup(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

// dart format on
