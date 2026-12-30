// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'host.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$HostFetchReplyDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is HostFetchReplyDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'HostFetchReplyDto()';
}


}

/// @nodoc
class $HostFetchReplyDtoCopyWith<$Res>  {
$HostFetchReplyDtoCopyWith(HostFetchReplyDto _, $Res Function(HostFetchReplyDto) __);
}


/// Adds pattern-matching-related methods to [HostFetchReplyDto].
extension HostFetchReplyDtoPatterns on HostFetchReplyDto {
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

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( HostFetchReplyDto_Ok value)?  ok,TResult Function( HostFetchReplyDto_Failed value)?  failed,required TResult orElse(),}){
final _that = this;
switch (_that) {
case HostFetchReplyDto_Ok() when ok != null:
return ok(_that);case HostFetchReplyDto_Failed() when failed != null:
return failed(_that);case _:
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

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( HostFetchReplyDto_Ok value)  ok,required TResult Function( HostFetchReplyDto_Failed value)  failed,}){
final _that = this;
switch (_that) {
case HostFetchReplyDto_Ok():
return ok(_that);case HostFetchReplyDto_Failed():
return failed(_that);}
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

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( HostFetchReplyDto_Ok value)?  ok,TResult? Function( HostFetchReplyDto_Failed value)?  failed,}){
final _that = this;
switch (_that) {
case HostFetchReplyDto_Ok() when ok != null:
return ok(_that);case HostFetchReplyDto_Failed() when failed != null:
return failed(_that);case _:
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

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( Uint8List field0)?  ok,TResult Function( HostFailureDto failure,  String message)?  failed,required TResult orElse(),}) {final _that = this;
switch (_that) {
case HostFetchReplyDto_Ok() when ok != null:
return ok(_that.field0);case HostFetchReplyDto_Failed() when failed != null:
return failed(_that.failure,_that.message);case _:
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

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( Uint8List field0)  ok,required TResult Function( HostFailureDto failure,  String message)  failed,}) {final _that = this;
switch (_that) {
case HostFetchReplyDto_Ok():
return ok(_that.field0);case HostFetchReplyDto_Failed():
return failed(_that.failure,_that.message);}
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

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( Uint8List field0)?  ok,TResult? Function( HostFailureDto failure,  String message)?  failed,}) {final _that = this;
switch (_that) {
case HostFetchReplyDto_Ok() when ok != null:
return ok(_that.field0);case HostFetchReplyDto_Failed() when failed != null:
return failed(_that.failure,_that.message);case _:
  return null;

}
}

}

/// @nodoc


class HostFetchReplyDto_Ok extends HostFetchReplyDto {
  const HostFetchReplyDto_Ok(this.field0): super._();
  

 final  Uint8List field0;

/// Create a copy of HostFetchReplyDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$HostFetchReplyDto_OkCopyWith<HostFetchReplyDto_Ok> get copyWith => _$HostFetchReplyDto_OkCopyWithImpl<HostFetchReplyDto_Ok>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is HostFetchReplyDto_Ok&&const DeepCollectionEquality().equals(other.field0, field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(field0));
}

@override
String toString() {
    return 'HostFetchReplyDto.ok(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $HostFetchReplyDto_OkCopyWith<$Res> implements $HostFetchReplyDtoCopyWith<$Res> {
  factory $HostFetchReplyDto_OkCopyWith(HostFetchReplyDto_Ok value, $Res Function(HostFetchReplyDto_Ok) _then) = _$HostFetchReplyDto_OkCopyWithImpl;
@useResult
$Res call({
 Uint8List field0
});




}
/// @nodoc
class _$HostFetchReplyDto_OkCopyWithImpl<$Res>
    implements $HostFetchReplyDto_OkCopyWith<$Res> {
  _$HostFetchReplyDto_OkCopyWithImpl(this._self, this._then);

  final HostFetchReplyDto_Ok _self;
  final $Res Function(HostFetchReplyDto_Ok) _then;

/// Create a copy of HostFetchReplyDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(HostFetchReplyDto_Ok(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as Uint8List,
  ));
}


}

/// @nodoc


class HostFetchReplyDto_Failed extends HostFetchReplyDto {
  const HostFetchReplyDto_Failed({required this.failure, required this.message}): super._();
  

 final  HostFailureDto failure;
 final  String message;

/// Create a copy of HostFetchReplyDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$HostFetchReplyDto_FailedCopyWith<HostFetchReplyDto_Failed> get copyWith => _$HostFetchReplyDto_FailedCopyWithImpl<HostFetchReplyDto_Failed>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is HostFetchReplyDto_Failed&&(identical(other.failure, failure) || other.failure == failure)&&(identical(other.message, message) || other.message == message));
}


@override
int get hashCode {
    return Object.hash(runtimeType,failure,message);
}

@override
String toString() {
    return 'HostFetchReplyDto.failed(failure: $failure, message: $message)';
}


}

/// @nodoc
abstract mixin class $HostFetchReplyDto_FailedCopyWith<$Res> implements $HostFetchReplyDtoCopyWith<$Res> {
  factory $HostFetchReplyDto_FailedCopyWith(HostFetchReplyDto_Failed value, $Res Function(HostFetchReplyDto_Failed) _then) = _$HostFetchReplyDto_FailedCopyWithImpl;
@useResult
$Res call({
 HostFailureDto failure, String message
});




}
/// @nodoc
class _$HostFetchReplyDto_FailedCopyWithImpl<$Res>
    implements $HostFetchReplyDto_FailedCopyWith<$Res> {
  _$HostFetchReplyDto_FailedCopyWithImpl(this._self, this._then);

  final HostFetchReplyDto_Failed _self;
  final $Res Function(HostFetchReplyDto_Failed) _then;

/// Create a copy of HostFetchReplyDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? failure = null,Object? message = null,}) {
  return _then(HostFetchReplyDto_Failed(
failure: null == failure ? _self.failure : failure // ignore: cast_nullable_to_non_nullable
as HostFailureDto,message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$HostResolveReplyDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is HostResolveReplyDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'HostResolveReplyDto()';
}


}

/// @nodoc
class $HostResolveReplyDtoCopyWith<$Res>  {
$HostResolveReplyDtoCopyWith(HostResolveReplyDto _, $Res Function(HostResolveReplyDto) __);
}


/// Adds pattern-matching-related methods to [HostResolveReplyDto].
extension HostResolveReplyDtoPatterns on HostResolveReplyDto {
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

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( HostResolveReplyDto_Ok value)?  ok,TResult Function( HostResolveReplyDto_Failed value)?  failed,required TResult orElse(),}){
final _that = this;
switch (_that) {
case HostResolveReplyDto_Ok() when ok != null:
return ok(_that);case HostResolveReplyDto_Failed() when failed != null:
return failed(_that);case _:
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

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( HostResolveReplyDto_Ok value)  ok,required TResult Function( HostResolveReplyDto_Failed value)  failed,}){
final _that = this;
switch (_that) {
case HostResolveReplyDto_Ok():
return ok(_that);case HostResolveReplyDto_Failed():
return failed(_that);}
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

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( HostResolveReplyDto_Ok value)?  ok,TResult? Function( HostResolveReplyDto_Failed value)?  failed,}){
final _that = this;
switch (_that) {
case HostResolveReplyDto_Ok() when ok != null:
return ok(_that);case HostResolveReplyDto_Failed() when failed != null:
return failed(_that);case _:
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

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( HostStreamDto field0)?  ok,TResult Function( HostFailureDto failure,  String message,  BigInt? retryAfterMs)?  failed,required TResult orElse(),}) {final _that = this;
switch (_that) {
case HostResolveReplyDto_Ok() when ok != null:
return ok(_that.field0);case HostResolveReplyDto_Failed() when failed != null:
return failed(_that.failure,_that.message,_that.retryAfterMs);case _:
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

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( HostStreamDto field0)  ok,required TResult Function( HostFailureDto failure,  String message,  BigInt? retryAfterMs)  failed,}) {final _that = this;
switch (_that) {
case HostResolveReplyDto_Ok():
return ok(_that.field0);case HostResolveReplyDto_Failed():
return failed(_that.failure,_that.message,_that.retryAfterMs);}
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

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( HostStreamDto field0)?  ok,TResult? Function( HostFailureDto failure,  String message,  BigInt? retryAfterMs)?  failed,}) {final _that = this;
switch (_that) {
case HostResolveReplyDto_Ok() when ok != null:
return ok(_that.field0);case HostResolveReplyDto_Failed() when failed != null:
return failed(_that.failure,_that.message,_that.retryAfterMs);case _:
  return null;

}
}

}

/// @nodoc


class HostResolveReplyDto_Ok extends HostResolveReplyDto {
  const HostResolveReplyDto_Ok(this.field0): super._();
  

 final  HostStreamDto field0;

/// Create a copy of HostResolveReplyDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$HostResolveReplyDto_OkCopyWith<HostResolveReplyDto_Ok> get copyWith => _$HostResolveReplyDto_OkCopyWithImpl<HostResolveReplyDto_Ok>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is HostResolveReplyDto_Ok&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'HostResolveReplyDto.ok(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $HostResolveReplyDto_OkCopyWith<$Res> implements $HostResolveReplyDtoCopyWith<$Res> {
  factory $HostResolveReplyDto_OkCopyWith(HostResolveReplyDto_Ok value, $Res Function(HostResolveReplyDto_Ok) _then) = _$HostResolveReplyDto_OkCopyWithImpl;
@useResult
$Res call({
 HostStreamDto field0
});




}
/// @nodoc
class _$HostResolveReplyDto_OkCopyWithImpl<$Res>
    implements $HostResolveReplyDto_OkCopyWith<$Res> {
  _$HostResolveReplyDto_OkCopyWithImpl(this._self, this._then);

  final HostResolveReplyDto_Ok _self;
  final $Res Function(HostResolveReplyDto_Ok) _then;

/// Create a copy of HostResolveReplyDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(HostResolveReplyDto_Ok(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as HostStreamDto,
  ));
}


}

/// @nodoc


class HostResolveReplyDto_Failed extends HostResolveReplyDto {
  const HostResolveReplyDto_Failed({required this.failure, required this.message, this.retryAfterMs}): super._();
  

 final  HostFailureDto failure;
/// Short, URL-free description for logs.
 final  String message;
 final  BigInt? retryAfterMs;

/// Create a copy of HostResolveReplyDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$HostResolveReplyDto_FailedCopyWith<HostResolveReplyDto_Failed> get copyWith => _$HostResolveReplyDto_FailedCopyWithImpl<HostResolveReplyDto_Failed>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is HostResolveReplyDto_Failed&&(identical(other.failure, failure) || other.failure == failure)&&(identical(other.message, message) || other.message == message)&&(identical(other.retryAfterMs, retryAfterMs) || other.retryAfterMs == retryAfterMs));
}


@override
int get hashCode {
    return Object.hash(runtimeType,failure,message,retryAfterMs);
}

@override
String toString() {
    return 'HostResolveReplyDto.failed(failure: $failure, message: $message, retryAfterMs: $retryAfterMs)';
}


}

/// @nodoc
abstract mixin class $HostResolveReplyDto_FailedCopyWith<$Res> implements $HostResolveReplyDtoCopyWith<$Res> {
  factory $HostResolveReplyDto_FailedCopyWith(HostResolveReplyDto_Failed value, $Res Function(HostResolveReplyDto_Failed) _then) = _$HostResolveReplyDto_FailedCopyWithImpl;
@useResult
$Res call({
 HostFailureDto failure, String message, BigInt? retryAfterMs
});




}
/// @nodoc
class _$HostResolveReplyDto_FailedCopyWithImpl<$Res>
    implements $HostResolveReplyDto_FailedCopyWith<$Res> {
  _$HostResolveReplyDto_FailedCopyWithImpl(this._self, this._then);

  final HostResolveReplyDto_Failed _self;
  final $Res Function(HostResolveReplyDto_Failed) _then;

/// Create a copy of HostResolveReplyDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? failure = null,Object? message = null,Object? retryAfterMs = freezed,}) {
  return _then(HostResolveReplyDto_Failed(
failure: null == failure ? _self.failure : failure // ignore: cast_nullable_to_non_nullable
as HostFailureDto,message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,retryAfterMs: freezed == retryAfterMs ? _self.retryAfterMs : retryAfterMs // ignore: cast_nullable_to_non_nullable
as BigInt?,
  ));
}


}

// dart format on
